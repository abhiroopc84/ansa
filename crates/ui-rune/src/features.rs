//! Local feature surfaces (clipboard, snippets, scripts, windows) and their actions.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use ansa_alpha::{
    ScriptService, SnippetService, clipboard_provider, script_provider, snippet_provider,
};
use ansa_clipboard::{
    CapturePolicy, ClipboardContent, ClipboardFilter, ClipboardService, InsertionConfig,
    InsertionOutcome, InsertionPolicy, InsertionTarget, TransactionPaste,
};
use ansa_domain::{Command, CommandId, CommandKind};
use ansa_platform_api::LaunchOutcome;
use ansa_platform_api::window::{WindowAction, WindowInfo, list_windows, perform_window_action};
use ansa_scripts::{RunId, ScriptEvent, ScriptId, ScriptLibrary, ScriptRunner};
use ansa_snippets::{PlaceholderContext, SnippetId, SnippetLibrary, expand_placeholders};
use ansa_storage::{
    ClipboardActivationAction, ExcludedApplication, RetentionPreset, SettingKey, SettingValue,
};
use rune::{TextEdit, Tx};

use crate::Launcher;
use crate::daily;
use crate::extensions::ExtensionMode;
use crate::link_preview::{LinkMetadata, LinkStage};
use crate::setup::SetupState;
use crate::views::camera::CameraUi;
use crate::views::clipboard::{
    ClipboardKind, ClipboardMode, ClipboardPreview, ClipboardRow, ClipboardStatus,
    ClipboardTypeFilter, FilePreviewEntry, ImagePreview, LinkPreview, LinkPreviewStatus,
};
use crate::views::scripts::{
    ConsoleStream, ScriptConsoleEvent, ScriptIntent, ScriptRow, ScriptsMode,
};
use crate::views::snippets::{SnippetIntent, SnippetMode, SnippetRow};
use crate::views::windows::WindowMode;

pub(crate) const MAX_FEATURE_ROWS: usize = 200;
pub(crate) const MAX_CLIPBOARD_PREVIEW_CHARS: usize = 64 * 1024;

pub(crate) fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FeatureKind {
    Clipboard,
    Snippets,
    Scripts,
    Windows,
    Extensions,
    Camera,
}

impl FeatureKind {
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            Self::Clipboard => "clipboard",
            Self::Snippets => "snippets",
            Self::Scripts => "scripts",
            Self::Windows => "windows",
            Self::Extensions => "extensions",
            Self::Camera => "camera",
        }
    }

    pub(crate) fn placeholder(self, catalog: bool) -> &'static str {
        match self {
            Self::Clipboard => "Search copied items…",
            Self::Snippets => "Search snippets…",
            Self::Scripts => "Search scripts…",
            Self::Windows if catalog => "Search window layouts…",
            Self::Windows => "Search open windows…",
            Self::Extensions => "Search extensions…",
            Self::Camera => "Camera",
        }
    }
}

pub(crate) fn window_settings_title_prefix(query: &str) -> bool {
    let lowered = query.trim_end().to_ascii_lowercase();
    let base = "window management";
    lowered.len() > base.len()
        && lowered.starts_with(base)
        && "window management settings".starts_with(&lowered)
}

pub(crate) fn is_window_catalog(query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    query == "window management" || query.starts_with("window management ")
}

pub(crate) fn feature_prefix(query: &str) -> Option<(FeatureKind, &str)> {
    let (head, rest) = query.split_once(' ').unwrap_or((query, ""));
    if cfg!(any(windows, target_os = "linux", target_os = "macos"))
        && head.eq_ignore_ascii_case("window")
    {
        let (second, filter) = rest.split_once(' ').unwrap_or((rest, ""));
        if rest.eq_ignore_ascii_case("management settings") {
            return None;
        }
        if second.eq_ignore_ascii_case("management") {
            return Some((FeatureKind::Windows, filter));
        }
        if cfg!(windows) && !rest.contains('|') {
            return None;
        }
    }
    match head.to_ascii_lowercase().as_str() {
        "clipboard" => Some((FeatureKind::Clipboard, rest)),
        "snippet" | "snippets" => Some((FeatureKind::Snippets, rest)),
        "script" | "scripts" => Some((FeatureKind::Scripts, rest)),
        "window" | "windows" => Some((FeatureKind::Windows, rest)),
        // Camera is never entered by typing a prefix: it starts hardware only
        // after the explicit Open Camera command is run.
        _ => None,
    }
}

#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
pub(crate) enum FeatureMode {
    Clipboard(ClipboardMode),
    Snippets(SnippetMode),
    Scripts(ScriptsMode),
    Windows(WindowMode),
    Extensions(ExtensionMode),
    Camera(CameraUi),
}

impl FeatureMode {
    pub(crate) fn kind(&self) -> FeatureKind {
        match self {
            Self::Clipboard(_) => FeatureKind::Clipboard,
            Self::Snippets(_) => FeatureKind::Snippets,
            Self::Scripts(_) => FeatureKind::Scripts,
            Self::Windows(_) => FeatureKind::Windows,
            Self::Extensions(_) => FeatureKind::Extensions,
            Self::Camera(_) => FeatureKind::Camera,
        }
    }

    pub(crate) fn set_query(&mut self, query: &str) {
        match self {
            Self::Clipboard(mode) => mode.apply_query(query),
            Self::Snippets(mode) => mode.apply_query(query),
            Self::Scripts(mode) => mode.apply_query(query),
            Self::Windows(mode) => {
                let filter = if mode.catalog {
                    query
                } else {
                    query
                        .split_once('|')
                        .map_or(query, |(filter, _)| filter.trim())
                };
                mode.apply_query(filter);
            }
            Self::Extensions(mode) => mode.query = query.to_owned(),
            Self::Camera(_) => {}
        }
    }

    pub(crate) fn select(&mut self, delta: i32) {
        match self {
            Self::Clipboard(mode) => mode.select(delta),
            Self::Snippets(mode) => mode.select(delta),
            Self::Scripts(mode) => mode.select(delta),
            Self::Windows(mode) => mode.select(delta),
            Self::Extensions(mode) => mode.select(delta),
            Self::Camera(mode) => {
                let _ = mode.cycle(delta);
            }
        }
    }

    pub(crate) fn select_index(&mut self, index: usize) {
        match self {
            Self::Clipboard(mode) => mode.select_index(index),
            Self::Snippets(mode) => mode.select_index(index),
            Self::Scripts(mode) => mode.select_index(index),
            Self::Windows(mode) => mode.select_index(index),
            Self::Extensions(mode) => mode.select_index(index),
            Self::Camera(mode) => mode.select_index(index),
        }
    }

    pub(crate) fn row_count(&self) -> usize {
        match self {
            Self::Clipboard(mode) => mode.visible_len(),
            Self::Snippets(mode) => mode.rows().len(),
            Self::Scripts(mode) => mode.visible_indices().len(),
            Self::Windows(mode) => mode.rows().len(),
            Self::Extensions(mode) => mode.row_count,
            Self::Camera(mode) => mode.device_count(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FormKind {
    Snippet { id: Option<String>, duplicate: bool },
    Script { id: Option<String>, duplicate: bool },
}

#[derive(Debug)]
pub(crate) struct FeatureForm {
    pub(crate) kind: FormKind,
    pub(crate) fields: Vec<TextEdit>,
    pub(crate) focus: usize,
    pub(crate) error: Option<String>,
    pub(crate) error_field: Option<usize>,
}

impl FeatureForm {
    fn new(kind: FormKind, values: Vec<String>, focus: usize) -> Self {
        Self {
            kind,
            fields: values.into_iter().map(TextEdit::new).collect(),
            focus,
            error: None,
            error_field: None,
        }
    }

    pub(crate) fn is_snippet(&self) -> bool {
        matches!(self.kind, FormKind::Snippet { .. })
    }

    pub(crate) fn title(&self) -> &'static str {
        match &self.kind {
            FormKind::Snippet {
                duplicate: true, ..
            } => "Duplicate Snippet",
            FormKind::Script {
                duplicate: true, ..
            } => "Duplicate Script",
            FormKind::Snippet { id: None, .. } => "Create Snippet",
            FormKind::Snippet { id: Some(_), .. } => "Edit Snippet",
            FormKind::Script { id: None, .. } => "Create Script",
            FormKind::Script { id: Some(_), .. } => "Edit Script",
        }
    }

    pub(crate) fn field_labels(&self) -> &'static [&'static str] {
        if self.is_snippet() {
            &["Name", "Keyword", "Tags", "Snippet"]
        } else {
            &[
                "Name",
                "Keyword",
                "Program",
                "Arguments",
                "Working directory",
                "Description",
            ]
        }
    }

    pub(crate) fn placeholders(&self) -> &'static [&'static str] {
        if self.is_snippet() {
            &[
                "Snippet name",
                "e.g. sig",
                "Add a tag…",
                "Enter the text you want to reuse…",
            ]
        } else {
            &[
                "Script name",
                "e.g. build",
                "Executable or script path",
                "e.g. --format \"plain text\"",
                "Inherit working directory",
                "Describe what this command does…",
            ]
        }
    }

    pub(crate) fn field_count(&self) -> usize {
        self.fields.len()
    }

    pub(crate) fn visible_lines(&self, index: usize) -> usize {
        match (self.is_snippet(), index) {
            (true, 3) => 4,
            (false, 3) => 3,
            (false, 5) => 3,
            _ => 1,
        }
    }

    pub(crate) fn values(&self) -> Vec<String> {
        self.fields.iter().map(|field| field.text.clone()).collect()
    }

    pub(crate) fn value(&self, index: usize) -> &str {
        self.fields
            .get(index)
            .map_or("", |field| field.text.as_str())
    }

    pub(crate) fn tab_order(&self) -> &'static [usize] {
        if self.is_snippet() {
            &[0, 3, 1, 2]
        } else {
            &[0, 5, 2, 3, 4, 1]
        }
    }

    fn validation(&self) -> Option<(usize, String)> {
        let values = self.values();
        let name = values.first().map_or("", String::as_str);
        let keyword = values.get(1).map_or("", String::as_str);
        if name.trim().is_empty() {
            return Some((0, "Enter a name.".into()));
        }
        let (max_name, max_keyword) = if self.is_snippet() {
            (
                ansa_snippets::MAX_NAME_CHARS,
                ansa_snippets::MAX_KEYWORD_CHARS,
            )
        } else {
            (
                ansa_scripts::MAX_NAME_CHARS,
                ansa_scripts::MAX_KEYWORD_CHARS,
            )
        };
        if name.trim().chars().count() > max_name {
            return Some((0, format!("Use {max_name} characters or fewer.")));
        }
        if keyword.trim().chars().count() > max_keyword {
            return Some((1, format!("Use {max_keyword} characters or fewer.")));
        }
        if self.is_snippet() {
            let body = values.get(3).map_or("", String::as_str);
            if body.trim().is_empty() {
                return Some((3, "Enter the text for this snippet.".into()));
            }
            if body.len() > ansa_snippets::MAX_BODY_BYTES {
                return Some((3, "This snippet exceeds the 32 KiB limit.".into()));
            }
            if keyword.trim().chars().any(char::is_whitespace) {
                return Some((1, "A snippet keyword cannot contain spaces.".into()));
            }
            let tags = self.effective_tags();
            if tags.len() > ansa_snippets::MAX_TAGS
                || tags.iter().any(|tag| {
                    tag.chars().count() > ansa_snippets::MAX_TAG_CHARS
                        || tag.chars().any(char::is_control)
                })
            {
                return Some((
                    2,
                    format!(
                        "Use up to {} tags of up to {} characters, without control characters.",
                        ansa_snippets::MAX_TAGS,
                        ansa_snippets::MAX_TAG_CHARS
                    ),
                ));
            }
        } else {
            let program = values.get(2).map_or("", String::as_str).trim();
            if program.is_empty() {
                return Some((2, "Choose a program or enter its path.".into()));
            }
            if program.len() > ansa_scripts::MAX_PROGRAM_BYTES {
                return Some((2, "This program path is too long.".into()));
            }
            if let Err(error) = split_arguments(values.get(3).map_or("", String::as_str)) {
                return Some((3, error.into()));
            }
            if values.get(4).map_or("", String::as_str).trim().len() > ansa_scripts::MAX_CWD_BYTES {
                return Some((4, "This working directory path is too long.".into()));
            }
            if values.get(5).map_or("", String::as_str).chars().count()
                > ansa_scripts::MAX_DESCRIPTION_CHARS
            {
                return Some((
                    5,
                    format!(
                        "Use {} characters or fewer.",
                        ansa_scripts::MAX_DESCRIPTION_CHARS
                    ),
                ));
            }
        }
        None
    }

    pub(crate) fn effective_tags(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        self.raw_tags()
            .into_iter()
            .filter(|tag| seen.insert(tag.to_lowercase()))
            .collect()
    }

    pub(crate) fn raw_tags(&self) -> Vec<String> {
        // Snippets store tags in field 2; scripts have no tags.
        if self.is_snippet() {
            self.value(2)
                .split(',')
                .map(str::trim)
                .filter(|tag| !tag.is_empty())
                .map(str::to_owned)
                .collect()
        } else {
            Vec::new()
        }
    }
}

/// Cached clipboard preferences loaded from durable settings.
#[derive(Debug, Clone)]
pub(crate) struct ClipboardUiSettings {
    pub(crate) enabled: bool,
    pub(crate) history_shortcut: String,
    pub(crate) sequential_shortcut: String,
    pub(crate) default_action: ClipboardActivationAction,
    pub(crate) retention: RetentionPreset,
    pub(crate) excluded_apps: Vec<ExcludedApplication>,
    pub(crate) ocr_enabled: bool,
}

impl Default for ClipboardUiSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            history_shortcut: "Ctrl+Shift+V".to_owned(),
            sequential_shortcut: "Ctrl+Shift+Alt+V".to_owned(),
            default_action: ClipboardActivationAction::Paste,
            retention: RetentionPreset::OneWeek,
            excluded_apps: ansa_storage::default_excluded_applications(),
            ocr_enabled: false,
        }
    }
}

impl ClipboardUiSettings {
    pub(crate) fn policy(&self, now: u64) -> CapturePolicy {
        let mut policy = CapturePolicy {
            max_age_secs: self.retention.max_age_secs_at(now),
            retention: Some(self.retention),
            ocr_enabled: self.ocr_enabled,
            ..CapturePolicy::default()
        };
        for app in &self.excluded_apps {
            policy.excluded_apps.push(app.id.clone());
            policy.excluded_apps.push(app.name.clone());
        }
        policy.normalized()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipboardConfirm {
    ClearHistory,
    DeleteAll,
}

#[derive(Debug, Clone)]
pub(crate) struct ClipboardEditState {
    pub(crate) id: u64,
    pub(crate) edit: TextEdit,
    pub(crate) error: Option<String>,
}

#[derive(Clone, Default)]
pub(crate) struct LinkImagePixels {
    pub(crate) image: Option<Arc<rune::Pixels>>,
}

/// Payload cached for the selected clipboard row so drag-out can hand the full
/// content to other applications without blocking on decryption.
#[derive(Clone, Default)]
pub(crate) struct ClipboardDragEntry {
    pub(crate) text: Option<String>,
    pub(crate) files: Vec<String>,
    pub(crate) image_path: Option<PathBuf>,
}

pub(crate) struct QuickLookMedia {
    pub(crate) player: rune::Player,
    pub(crate) path: String,
    pub(crate) is_audio: bool,
}

pub(crate) struct QuickLookState {
    pub(crate) title: String,
    pub(crate) kind: ClipboardKind,
    pub(crate) text: Option<String>,
    pub(crate) image: Option<Arc<rune::Pixels>>,
    pub(crate) media: Option<QuickLookMedia>,
    pub(crate) note: Option<String>,
}

pub(crate) struct LocalFeatures {
    pub(crate) mode: Option<FeatureMode>,
    pub(crate) parked_scripts: Option<ScriptsMode>,
    pub(crate) snippets: Option<SnippetService>,
    pub(crate) scripts: Option<ScriptService>,
    pub(crate) clipboard: Option<ClipboardService>,
    pub(crate) clipboard_settings: ClipboardUiSettings,
    pub(crate) clipboard_edit: Option<ClipboardEditState>,
    pub(crate) clipboard_confirm: Option<ClipboardConfirm>,
    pub(crate) clipboard_type_open: bool,
    pub(crate) clipboard_menu: Option<usize>,
    pub(crate) ocr_worker: Option<crate::ocr_worker::OcrWorker>,
    pub(crate) ocr_errors: HashMap<u64, String>,
    pub(crate) quick_look: Option<QuickLookState>,
    pub(crate) drag_cache: HashMap<u64, ClipboardDragEntry>,
    pub(crate) feature_menu: Option<usize>,
    pub(crate) form: Option<FeatureForm>,
    pub(crate) form_menu: Option<usize>,
    pub(crate) runner: ScriptRunner,
    pub(crate) extension_runner: ScriptRunner,
    pub(crate) last_extension_poll: Instant,
    pub(crate) active_run: Option<(RunId, String)>,
    pub(crate) active_script_id: Option<String>,
    pub(crate) windows_fixture: Option<Vec<(WindowInfo, Option<String>)>>,
    pub(crate) windows: Vec<WindowInfo>,
    pub(crate) window_menu: Option<usize>,
    #[cfg(windows)]
    pub(crate) window_target: Option<ansa_platform_api::window::management::Target>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) unix_window_commands: Vec<&'static str>,
    #[cfg(target_os = "linux")]
    pub(crate) x11_placement_target:
        Option<ansa_platform_api::window::management::X11PlacementTarget>,
    #[cfg(target_os = "linux")]
    pub(crate) x11_workspace_target:
        Option<ansa_platform_api::window::management::X11PlacementTarget>,
    pub(crate) insertion_target: Option<InsertionTarget>,
    pub(crate) invocation: u64,
    pub(crate) warning: Option<String>,
    pub(crate) link_cache: HashMap<String, LinkPreview>,
    pub(crate) link_pixels: HashMap<String, LinkImagePixels>,
    pub(crate) link_loading: HashSet<String>,
    pub(crate) image_cache: HashMap<u64, Arc<rune::Pixels>>,
    pub(crate) notice: Option<String>,
    pub(crate) snippets_attempted: bool,
    pub(crate) scripts_attempted: bool,
    pub(crate) clipboard_attempted: bool,
}

impl Default for LocalFeatures {
    fn default() -> Self {
        Self {
            mode: None,
            parked_scripts: None,
            snippets: None,
            scripts: None,
            clipboard: None,
            clipboard_settings: ClipboardUiSettings::default(),
            clipboard_edit: None,
            clipboard_confirm: None,
            clipboard_type_open: false,
            clipboard_menu: None,
            ocr_worker: None,
            ocr_errors: HashMap::new(),
            quick_look: None,
            drag_cache: HashMap::new(),
            feature_menu: None,
            form: None,
            form_menu: None,
            runner: ScriptRunner::new(),
            extension_runner: ScriptRunner::new(),
            last_extension_poll: Instant::now(),
            active_run: None,
            active_script_id: None,
            windows_fixture: None,
            windows: Vec::new(),
            window_menu: None,
            #[cfg(windows)]
            window_target: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            unix_window_commands: Vec::new(),
            #[cfg(target_os = "linux")]
            x11_placement_target: None,
            #[cfg(target_os = "linux")]
            x11_workspace_target: None,
            insertion_target: None,
            invocation: 0,
            warning: None,
            link_cache: HashMap::new(),
            link_pixels: HashMap::new(),
            link_loading: HashSet::new(),
            image_cache: HashMap::new(),
            notice: None,
            snippets_attempted: false,
            scripts_attempted: false,
            clipboard_attempted: false,
        }
    }
}

impl std::fmt::Debug for LocalFeatures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalFeatures")
            .field("mode", &self.mode.as_ref().map(FeatureMode::kind))
            .field("has_clipboard", &self.clipboard.is_some())
            .field("has_snippets", &self.snippets.is_some())
            .field("has_scripts", &self.scripts.is_some())
            .field(
                "active_run",
                &self.active_run.as_ref().map(|(id, _)| id.get()),
            )
            .finish()
    }
}

pub(crate) fn split_arguments(input: &str) -> Result<Vec<String>, &'static str> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = input.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '\\' => match chars.peek().copied() {
                Some(next) if next.is_whitespace() || matches!(next, '"' | '\'' | '\\') => {
                    current.push(chars.next().expect("peeked character"));
                    started = true;
                }
                _ => {
                    current.push('\\');
                    started = true;
                }
            },
            '"' | '\'' if quote.is_none() => {
                quote = Some(character);
                started = true;
            }
            '"' | '\'' if quote == Some(character) => {
                quote = None;
            }
            character if character.is_whitespace() && quote.is_none() => {
                if started {
                    arguments.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            character => {
                current.push(character);
                started = true;
            }
        }
    }
    if quote.is_some() {
        return Err("Close the quoted argument before saving.");
    }
    if started {
        arguments.push(current);
    }
    Ok(arguments)
}

pub(crate) fn quote_arguments(arguments: &[String]) -> String {
    arguments
        .iter()
        .map(|argument| {
            if argument.is_empty()
                || argument.chars().any(|character| {
                    character.is_whitespace() || matches!(character, '"' | '\'' | '\\')
                })
            {
                format!(
                    "\"{}\"",
                    argument.replace('\\', "\\\\").replace('"', "\\\"")
                )
            } else {
                argument.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn duplicate_name(name: &str, max_chars: usize) -> String {
    let prefix: String = name.chars().take(max_chars - " Copy".len()).collect();
    format!("{} Copy", prefix.trim_end())
}

fn filter_from_ui(filter: ClipboardTypeFilter) -> ClipboardFilter {
    match filter {
        ClipboardTypeFilter::All => ClipboardFilter::All,
        ClipboardTypeFilter::Text => ClipboardFilter::Text,
        ClipboardTypeFilter::Images => ClipboardFilter::Images,
        ClipboardTypeFilter::Files => ClipboardFilter::Files,
        ClipboardTypeFilter::Colors => ClipboardFilter::Colors,
        ClipboardTypeFilter::Links => ClipboardFilter::Links,
        ClipboardTypeFilter::Emails => ClipboardFilter::Emails,
    }
}

fn file_preview_kind(path: &str, is_directory: bool) -> &'static str {
    if is_directory {
        return "Folder";
    }
    let extension = std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" => "Image",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "opus" => "Audio",
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "m4v" | "wmv" => "Video",
        "pdf" => "PDF",
        "txt" | "md" | "rs" | "toml" | "json" | "xml" | "yaml" | "yml" | "js" | "ts" | "css"
        | "html" | "py" | "sh" | "ps1" => "Document",
        _ => "File",
    }
}

fn clipboard_rows(matches: &[ansa_clipboard::ClipboardMatch]) -> Vec<ClipboardRow> {
    matches
        .iter()
        .map(|hit| {
            let kind = ClipboardKind::classify(&hit.item, &hit.preview);
            let label = match kind {
                ClipboardKind::Image | ClipboardKind::Files => hit.item.summary.label(),
                _ => one_line(&hit.preview, 120),
            };
            let (characters, dimensions) = match hit.item.summary {
                ansa_clipboard::ItemSummary::Text { characters } => (Some(characters), None),
                ansa_clipboard::ItemSummary::Image { width, height } => {
                    (None, (width > 0 && height > 0).then_some((width, height)))
                }
                _ => (None, None),
            };
            let classification = hit
                .item
                .classification
                .unwrap_or_else(|| ansa_clipboard::classify_text(&hit.preview).summary());
            let url = (kind == ClipboardKind::Link)
                .then(|| {
                    ansa_clipboard::classify_text(&hit.preview)
                        .links
                        .first()
                        .map(|link| link.normalized_url())
                })
                .flatten();
            ClipboardRow {
                id: hit.item.id,
                preview: hit.preview.clone(),
                label,
                kind,
                source: hit.item.source.clone(),
                format: hit.item.format.label().to_owned(),
                summary: hit.item.summary.label(),
                characters,
                dimensions,
                url,
                pinned: hit.item.pinned,
                pin_order: hit.item.pin_order,
                classification,
                ocr_status: hit.item.ocr_status,
                modified_at: hit.item.modified_at,
                captured_at: hit.item.captured_at,
                first_copied_at: hit.item.first_copied_at.unwrap_or(hit.item.captured_at),
                last_copied_at: hit.item.last_copied_at.unwrap_or(hit.item.captured_at),
                copy_count: hit.item.copy_count,
            }
        })
        .collect()
}

fn one_line(value: &str, limit: usize) -> String {
    let line = value.lines().next().unwrap_or_default();
    let mut text: String = line.chars().take(limit).collect();
    if line.chars().count() > limit {
        text.push('…');
    }
    text
}

fn snippet_rows(library: &SnippetLibrary) -> Vec<SnippetRow> {
    library
        .iter()
        .map(|snippet| {
            SnippetRow::new(
                snippet.id().as_str(),
                snippet.name(),
                snippet.keyword().map(str::to_owned),
                snippet.tags().to_vec(),
                snippet.body(),
            )
        })
        .collect()
}

fn script_rows(library: &ScriptLibrary) -> Vec<ScriptRow> {
    library
        .iter()
        .map(|script| {
            let mut row = ScriptRow::new(
                script.id.as_str(),
                script.name.clone(),
                script.program.clone(),
            );
            row.keyword = script.keyword.clone();
            row.args = script.args.clone();
            row.cwd = script
                .cwd
                .as_ref()
                .map(|path| path.to_string_lossy().into_owned());
            row.description = script.description.clone();
            row
        })
        .collect()
}

impl Launcher {
    pub(crate) fn ensure_local_services(&mut self) {
        let Some(driver) = self.driver.as_ref() else {
            return;
        };
        if !self.local.snippets_attempted {
            self.local.snippets_attempted = true;
            match SnippetService::load(driver) {
                Ok(service) => {
                    if let Some(warning) = service.warning() {
                        self.local.warning = Some(warning.to_owned());
                    }
                    self.local.snippets = Some(service);
                }
                Err(error) => self.local.warning = Some(error.to_string()),
            }
        }
        if !self.local.scripts_attempted {
            self.local.scripts_attempted = true;
            match ScriptService::load(driver) {
                Ok(service) => {
                    if let Some(warning) = service.warning() {
                        self.local.warning = Some(warning.to_owned());
                    }
                    self.local.scripts = Some(service);
                }
                Err(error) => self.local.warning = Some(error.to_string()),
            }
        }
        if !self.local.clipboard_attempted {
            self.local.clipboard_attempted = true;
            self.local.clipboard_settings = load_clipboard_settings(driver);
            let policy = self.local.clipboard_settings.policy(unix_now());
            match driver.open_clipboard(policy.clone()) {
                Ok(mut service) => {
                    let _ = service.update_policy(policy, unix_now());
                    service.set_paused(clipboard_flag(driver, SettingKey::ClipboardPaused));
                    service.set_private_mode(clipboard_flag(driver, SettingKey::ClipboardPrivate));
                    self.local.clipboard = Some(service);
                }
                Err(error) => self.local.warning = Some(error.to_string()),
            }
        }
    }

    pub(crate) fn rebuild_feature_providers(&mut self) {
        let matches = self
            .local
            .clipboard
            .as_mut()
            .and_then(|service| service.search("", 80).ok());
        if let Some(matches) = matches {
            self.registry
                .register_provider(clipboard_provider(&matches));
        } else {
            self.registry.register_provider(clipboard_provider(&[]));
        }
        if let Some(service) = self.local.snippets.as_ref() {
            self.registry
                .register_provider(snippet_provider(service.library()));
        } else {
            self.registry
                .register_provider(snippet_provider(&SnippetLibrary::new()));
        }
        if let Some(service) = self.local.scripts.as_ref() {
            self.registry
                .register_provider(script_provider(service.library()));
        } else {
            self.registry
                .register_provider(script_provider(&ScriptLibrary::new()));
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            let windows = self.window_provider_entries();
            self.registry
                .register_provider(ansa_alpha::unix_window_provider(
                    &windows,
                    &self.local.unix_window_commands,
                    &self.window.settings,
                ));
        }
        #[cfg(windows)]
        {
            let windows = self.window_provider_entries();
            self.registry
                .register_provider(ansa_alpha::window_provider(&windows));
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        {
            let windows = self.window_provider_entries();
            self.registry
                .register_provider(ansa_alpha::window_provider(&windows));
        }
        let extension_commands = self.extensions.commands();
        self.registry
            .register_provider(ansa_alpha::FeatureCommandProvider::new(
                ansa_extensions::EXTENSION_PROVIDER_NAME,
                ansa_extensions::EXTENSION_PROVIDER_PRIORITY,
                extension_commands,
            ));
    }

    /// Applies the provider results for the current query token. The engine's
    /// local ranker only sees the composed catalog, while feature providers
    /// supply window commands, clipboard rows, snippets and scripts.
    pub(crate) fn refresh_provider_results(&mut self, token: ansa_core::QueryToken) {
        if self.engine.query().trim().is_empty() {
            return;
        }
        let limit = self
            .persisted_settings
            .as_ref()
            .and_then(|settings| settings.maximum_results.parse::<usize>().ok())
            .filter(|limit| *limit > 0)
            .unwrap_or(50);
        let query = self.engine.query().to_owned();
        let results = self
            .registry
            .search_with(&query, self.engine.signals(), limit);
        let mut commands: Vec<Command> = results.into_iter().map(|result| result.command).collect();
        if self.ai.config.enabled {
            let mut fallbacks = self.ai_fallback_commands(&query);
            let remaining = limit.saturating_sub(commands.len());
            fallbacks.truncate(remaining.min(4));
            let insert_at = commands.len().min(8);
            for (offset, command) in fallbacks.into_iter().enumerate() {
                commands.insert(insert_at + offset, command);
            }
        }
        self.engine.apply_batch(token, commands);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn load_unix_window_commands(&mut self) {
        #[cfg(target_os = "linux")]
        let commands = ansa_platform_api::window::management::x11_command_ids().unwrap_or_default();
        #[cfg(target_os = "macos")]
        let commands =
            ansa_platform_api::window::management::macos_command_ids().unwrap_or_default();
        if commands != self.local.unix_window_commands {
            self.local.unix_window_commands = commands;
            self.rebuild_feature_providers();
            self.resync_search();
        }
    }

    fn window_provider_entries(&self) -> Vec<WindowInfo> {
        if let Some(fixture) = &self.local.windows_fixture {
            return fixture.iter().map(|(info, _)| info.clone()).collect();
        }
        self.local.windows.clone()
    }

    pub(crate) fn on_query_changed(&mut self, tx: &mut Tx) {
        let query = self.query.text.clone();
        if let Some(emoji) = daily::emoji_mode_query(&query) {
            self.leave_feature_mode();
            let emoji = emoji.to_owned();
            self.emoji_query = Some(emoji.clone());
            match daily::search_emoji(&emoji, daily::EMOJI_LIMIT) {
                Ok(results) => {
                    self.emoji_results = results;
                    self.emoji_selected = 0;
                    self.emoji_error = None;
                }
                Err(error) => {
                    self.emoji_results.clear();
                    self.emoji_error = Some(error);
                }
            }
            self.engine.set_query("");
            self.status = format!("emoji · {} match(es)", self.emoji_results.len());
            self.sync_window_height(tx);
            return;
        }
        if self.emoji_query.take().is_some() {
            self.emoji_results.clear();
            self.emoji_selected = 0;
            self.emoji_error = None;
        }
        if self.form_open() || self.setup.is_some() {
            return;
        }
        if self.ai.config.enabled && self.local.mode.is_none() && !self.ai.quick.open {
            let trimmed_start = query.trim_start();
            let lower = trimmed_start.to_ascii_lowercase();
            for prefix in ["ai ", "ask "] {
                if lower.starts_with(prefix) {
                    let rest = trimmed_start[prefix.len()..].trim_start().to_owned();
                    self.open_quick_ai(&rest, tx);
                    return;
                }
            }
        }
        if self.update_feature_mode(tx) {
            return;
        }
        let token = self.engine.set_query(&query);
        self.refresh_provider_results(token);
        self.engine.clear_selection();
        let max_results = crate::views::launcher::MAX_SEARCH_RESULTS;
        if let Some(index) = self.engine.selected_index()
            && index >= max_results
        {
            self.engine.select_index(max_results - 1);
        }
        self.panel = None;
        self.detail = None;
        self.home_selected = 0;
        self.sync_window_height(tx);
    }

    /// Recomputes the feature mode from the root query. Returns true when a
    /// feature surface now owns the query.
    pub(crate) fn update_feature_mode(&mut self, tx: &mut Tx) -> bool {
        if window_settings_title_prefix(&self.query.text) {
            if self.local.mode.take().is_some() {
                self.leave_feature_mode();
            }
            return false;
        }
        if let Some(entry) = self.extension_entry(&self.query.text) {
            self.open_extension_entry(entry, tx);
            return true;
        }
        let catalog = is_window_catalog(&self.query.text);
        let Some((kind, rest)) = feature_prefix(&self.query.text) else {
            if self.local.mode.take().is_some() {
                self.leave_feature_mode();
            }
            return false;
        };
        let rest = rest.to_owned();
        let switching = self.local.mode.as_ref().map(FeatureMode::kind) != Some(kind)
            || matches!(&self.local.mode, Some(FeatureMode::Windows(mode)) if mode.catalog != catalog);
        if switching {
            self.leave_feature_mode();
            self.ensure_local_services();
            self.rebuild_feature_providers();
            self.local.mode = Some(self.open_feature_mode(kind, catalog));
            if kind == FeatureKind::Windows && catalog {
                self.update_window_catalog();
            }
            self.local.clipboard_type_open = false;
            self.local.clipboard_menu = None;
            if kind == FeatureKind::Windows && !catalog {
                self.refresh_windows();
            }
            self.feature_edit = TextEdit::new(rest.clone());
            self.feature_edit.focused = true;
            self.query.focused = false;
            self.query.replace_text("");
            tx.focus("feature-search", false);
        }
        if kind == FeatureKind::Clipboard {
            self.refresh_clipboard_rows(&rest);
        } else if kind == FeatureKind::Extensions {
            self.refresh_extension_mode(rest.clone());
        } else if let Some(mode) = self.local.mode.as_mut() {
            mode.set_query(&rest);
        }
        self.sync_window_height(tx);
        true
    }

    pub(crate) fn leave_feature_mode(&mut self) {
        match self.local.mode.take() {
            Some(FeatureMode::Scripts(mode)) => self.local.parked_scripts = Some(mode),
            Some(FeatureMode::Extensions(mode)) => {
                if let Some(active) = mode.active_run {
                    let _ = self
                        .local
                        .extension_runner
                        .cancel(ansa_scripts::RunId::from(active.run_id));
                }
                while self.local.extension_runner.try_recv().is_some() {}
            }
            Some(FeatureMode::Camera(mode)) => {
                // Closing camera mode invalidates any pending native save
                // dialog; its late callback is ignored by request id.
                if mode.dialog_open() {
                    self.camera_dialog = None;
                    self.suppress_focus_dismiss = false;
                }
            }
            Some(_) | None => {}
        }
        self.local.form = None;
        self.local.feature_menu = None;
        self.local.clipboard_menu = None;
        self.local.clipboard_type_open = false;
        self.local.window_menu = None;
    }

    fn open_feature_mode(&mut self, kind: FeatureKind, catalog: bool) -> FeatureMode {
        match kind {
            FeatureKind::Clipboard => {
                let rows = self
                    .local
                    .clipboard
                    .as_mut()
                    .and_then(|service| service.search("", MAX_FEATURE_ROWS).ok())
                    .map(|matches| clipboard_rows(&matches))
                    .unwrap_or_default();
                let mut mode = ClipboardMode::open(rows);
                mode.set_now(unix_now());
                if let Some(service) = self.local.clipboard.as_ref() {
                    let state = service.state();
                    mode.set_session(state.locked, state.paused, state.private_mode);
                }
                FeatureMode::Clipboard(mode)
            }
            FeatureKind::Snippets => FeatureMode::Snippets(SnippetMode::open(
                self.local
                    .snippets
                    .as_ref()
                    .map(|service| snippet_rows(service.library()))
                    .unwrap_or_default(),
            )),
            FeatureKind::Scripts => {
                let rows = self
                    .local
                    .scripts
                    .as_ref()
                    .map(|service| script_rows(service.library()))
                    .unwrap_or_default();
                let mut mode = self.local.parked_scripts.take().unwrap_or_default();
                mode.replace_rows(rows);
                FeatureMode::Scripts(mode)
            }
            FeatureKind::Windows => {
                let base = WindowMode::open(catalog);
                #[cfg(windows)]
                let mut mode = base;
                #[cfg(not(windows))]
                let mode = base;
                if let Some(fixture) = &self.local.windows_fixture {
                    #[cfg(windows)]
                    mode.replace_fixture(fixture.clone());
                    #[cfg(not(windows))]
                    {
                        let _ = fixture;
                    }
                } else if !catalog && cfg!(windows) {
                    #[cfg(windows)]
                    mode.replace_snapshot(WindowMode::checked_snapshot(None));
                }
                FeatureMode::Windows(mode)
            }
            FeatureKind::Extensions => {
                FeatureMode::Extensions(ExtensionMode::manager(String::new()))
            }
            FeatureKind::Camera => FeatureMode::Camera(CameraUi::start()),
        }
    }

    pub(crate) fn active_feature_kind(&self) -> Option<FeatureKind> {
        self.local.mode.as_ref().map(FeatureMode::kind)
    }

    pub(crate) fn on_feature_query_changed(&mut self) {
        let query = self.feature_edit.text.clone();
        let Some(mode) = self.local.mode.as_mut() else {
            return;
        };
        let kind = mode.kind();
        if kind == FeatureKind::Clipboard {
            self.refresh_clipboard_rows(&query);
        } else if kind == FeatureKind::Extensions {
            self.refresh_extension_mode(query);
            if let Some(FeatureMode::Extensions(extension)) = self.local.mode.as_mut()
                && extension.is_manager()
            {
                extension.selected = 0;
            }
        } else {
            mode.set_query(&query);
        }
    }

    pub(crate) fn feature_navigate(&mut self, delta: i32) {
        if let Some(mode) = self.local.mode.as_mut() {
            if let FeatureMode::Extensions(extension) = mode
                && !extension.is_running()
            {
                extension.console.clear();
            }
            mode.select(delta);
        }
        if self.active_feature_kind() == Some(FeatureKind::Clipboard) {
            self.load_clipboard_preview();
        }
    }

    pub(crate) fn select_feature_row(&mut self, index: usize) {
        if let Some(mode) = self.local.mode.as_mut() {
            if let FeatureMode::Extensions(extension) = mode
                && !extension.is_running()
            {
                extension.console.clear();
            }
            mode.select_index(index);
        }
        if self.active_feature_kind() == Some(FeatureKind::Clipboard) {
            self.load_clipboard_preview();
        }
    }

    pub(crate) fn refresh_clipboard_rows(&mut self, query: &str) {
        let filter = match self.local.mode.as_ref() {
            Some(FeatureMode::Clipboard(mode)) => filter_from_ui(mode.type_filter()),
            _ => ClipboardFilter::All,
        };
        let Some(service) = self.local.clipboard.as_mut() else {
            return;
        };
        let Ok(matches) = service.search_filtered(query, filter, MAX_FEATURE_ROWS) else {
            return;
        };
        let rows = clipboard_rows(&matches);
        let state = service.state();
        if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
            mode.set_now(unix_now());
            mode.set_rows(rows);
            mode.set_session(state.locked, state.paused, state.private_mode);
        }
        self.load_clipboard_preview();
    }

    pub(crate) fn cycle_clipboard_type_filter(&mut self) {
        let next = match self.local.mode.as_ref() {
            Some(FeatureMode::Clipboard(mode)) => mode.type_filter().next(),
            _ => return,
        };
        self.set_clipboard_type_filter(next);
    }

    pub(crate) fn set_clipboard_type_filter(&mut self, filter: ClipboardTypeFilter) {
        if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
            mode.set_type_filter(filter);
        }
        self.local.clipboard_type_open = false;
        let query = self.feature_edit.text.clone();
        self.refresh_clipboard_rows(&query);
    }

    pub(crate) fn load_clipboard_preview(&mut self) {
        let row = match self.local.mode.as_ref() {
            Some(FeatureMode::Clipboard(mode)) => mode.selected().cloned(),
            _ => None,
        };
        let Some(row) = row else {
            if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
                mode.set_preview(None);
            }
            return;
        };
        if let Some(preview) = self.cached_preview(&row) {
            if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
                mode.set_preview(Some(preview));
            }
            return;
        }
        let decrypted = match self.local.clipboard.as_mut() {
            Some(service) => service.store_mut().decrypt_item(row.id),
            None => return,
        };
        let mut text;
        let mut url = row.url.clone();
        let mut characters = row.characters;
        let mut files = Vec::new();
        let mut image_preview = ImagePreview::Unavailable;
        let mut drag_entry = ClipboardDragEntry::default();
        match decrypted {
            Ok(decrypted) => {
                let image_png = decrypted.content.to_png_bytes();
                let image_drag_path =
                    if matches!(&decrypted.content, ClipboardContent::Image { .. }) {
                        let cached = self
                            .local
                            .drag_cache
                            .get(&row.id)
                            .and_then(|entry| entry.image_path.clone());
                        cached.or_else(|| {
                            self.local
                                .clipboard
                                .as_mut()
                                .and_then(|service| service.store_mut().image_drag_job(row.id).ok())
                                .and_then(|job| job())
                        })
                    } else {
                        None
                    };
                match &decrypted.content {
                    ClipboardContent::Text(value) => {
                        text = value.clone();
                        drag_entry.text = Some(text.clone());
                        if row.kind == ClipboardKind::Link {
                            url = ansa_clipboard::classify_text(&text)
                                .links
                                .first()
                                .map(|link| link.normalized_url());
                        }
                        characters = characters.or_else(|| Some(text.chars().count()));
                    }
                    ClipboardContent::FileList(paths) => {
                        text = paths.join("\n");
                        characters = characters.or_else(|| Some(text.chars().count()));
                        drag_entry.files = paths.clone();
                        drag_entry.text = Some(text.clone());
                        files = ansa_clipboard::inspect_files(paths)
                            .into_iter()
                            .map(|entry| FilePreviewEntry {
                                kind: file_preview_kind(&entry.path, entry.is_directory),
                                path: entry.path,
                                exists: entry.exists,
                            })
                            .collect();
                    }
                    ClipboardContent::Image { .. } => {
                        image_preview = image_png
                            .as_deref()
                            .map_or(ImagePreview::Unavailable, |bytes| {
                                self.decode_image_preview(row.id, bytes)
                            });
                        drag_entry.image_path = image_drag_path;
                        text = row.preview.clone();
                        characters = None;
                    }
                }
            }
            Err(error) => {
                if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
                    mode.set_preview(None);
                    mode.set_status(ClipboardStatus::Message(format!(
                        "Preview unavailable: {error}"
                    )));
                }
                return;
            }
        }
        let total_chars = characters.unwrap_or_else(|| text.chars().count());
        let truncated = text.chars().count() > MAX_CLIPBOARD_PREVIEW_CHARS;
        if truncated {
            text = text.chars().take(MAX_CLIPBOARD_PREVIEW_CHARS).collect();
        }
        let words = text.split_whitespace().count();
        let link_url = (row.kind == ClipboardKind::Link)
            .then(|| url.clone().unwrap_or_default())
            .filter(|value| !value.is_empty());
        let cached = link_url
            .as_ref()
            .and_then(|value| self.local.link_cache.get(value).cloned());
        let link = (row.kind == ClipboardKind::Link)
            .then(|| cached.clone().unwrap_or_else(LinkPreview::loading));
        let color = (row.kind == ClipboardKind::Color)
            .then(|| ansa_clipboard::parse_color(&text))
            .flatten();
        self.local.drag_cache.insert(row.id, drag_entry);
        let ocr_text = (row.ocr_status == ansa_clipboard::OcrStatus::Ready)
            .then(|| {
                self.local
                    .clipboard
                    .as_mut()
                    .and_then(|service| service.ocr_text(row.id).ok())
                    .flatten()
                    .map(|value| value.chars().take(4096).collect::<String>())
            })
            .flatten();
        let ocr_error = self.local.ocr_errors.get(&row.id).cloned();
        let preview = ClipboardPreview {
            kind: row.kind,
            text,
            characters: total_chars,
            words,
            dimensions: row.dimensions,
            url,
            truncated,
            source: row.source.clone(),
            first_copied_at: row.first_copied_at,
            last_copied_at: row.last_copied_at,
            copy_count: row.copy_count,
            pinned: row.pinned,
            image: image_preview,
            link,
            color,
            ocr_status: row.ocr_status,
            ocr_text,
            ocr_error,
            files,
        };
        if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
            mode.set_preview(Some(preview));
        }
        if let Some(url) = link_url
            && cached.is_none()
            && self.local.link_loading.insert(url.clone())
        {
            self.start_link_preview_fetch(url);
        }
    }

    fn cached_preview(&self, _row: &ClipboardRow) -> Option<ClipboardPreview> {
        None
    }

    fn decode_image_preview(&mut self, id: u64, bytes: &[u8]) -> ImagePreview {
        if let Some(pixels) = self.local.image_cache.get(&id) {
            return ImagePreview::Ready(Arc::clone(pixels));
        }
        match image::load_from_memory(bytes) {
            Ok(image) => {
                let rgba = image.to_rgba8();
                let (width, height) = rgba.dimensions();
                let pixels = rune::Pixels::from_rgba(width, height, rgba.into_raw());
                let pixels = Arc::new(pixels);
                self.local.image_cache.insert(id, Arc::clone(&pixels));
                ImagePreview::Ready(pixels)
            }
            Err(_) => ImagePreview::Unavailable,
        }
    }

    fn start_link_preview_fetch(&mut self, url: String) {
        let handle = self.handle.clone();
        let url_for_thread = url.clone();
        std::thread::spawn(move || {
            let mut metadata: Option<LinkMetadata> = None;
            let mut images = crate::link_preview::LinkImages::default();
            let result = crate::link_preview::fetch(&url_for_thread, |stage| match stage {
                LinkStage::Metadata(value) => metadata = Some(value),
                LinkStage::Images(value) => images = value,
            });
            let (preview, pixels) = match result {
                Ok(()) => {
                    let metadata = metadata.unwrap_or(LinkMetadata {
                        title: None,
                        description: None,
                        site_name: None,
                        final_url: url_for_thread.clone(),
                    });
                    let pixels = LinkImagePixels {
                        image: images.image.as_ref().and_then(decode_preview_image),
                    };
                    (
                        LinkPreview {
                            title: metadata.title,
                            description: metadata.description,
                            site_name: metadata.site_name,
                            image: images.image,
                            favicon: images.favicon,
                            status: LinkPreviewStatus::Ready,
                        },
                        pixels,
                    )
                }
                Err(reason) => (LinkPreview::failed(reason), LinkImagePixels::default()),
            };
            handle.update(move |launcher, _tx| {
                launcher.local.link_loading.remove(&url_for_thread);
                launcher
                    .local
                    .link_cache
                    .insert(url_for_thread.clone(), preview);
                launcher
                    .local
                    .link_pixels
                    .insert(url_for_thread.clone(), pixels);
                if launcher.active_feature_kind() == Some(FeatureKind::Clipboard) {
                    launcher.load_clipboard_preview();
                }
            });
        });
    }

    pub(crate) fn poll_clipboard_capture(&mut self) -> bool {
        let Some(driver) = self.driver.as_ref() else {
            return false;
        };
        if !self.local.clipboard_settings.enabled
            || clipboard_flag(driver, SettingKey::ClipboardPaused)
        {
            return false;
        }
        let Some(service) = self.local.clipboard.as_mut() else {
            return false;
        };
        let now = unix_now();
        match service.poll(now) {
            Ok(ansa_clipboard::CaptureReport::Stored(_)) => {
                self.rebuild_feature_providers();
                if self.active_feature_kind() == Some(FeatureKind::Clipboard) {
                    let query = self.feature_edit.text.clone();
                    self.refresh_clipboard_rows(&query);
                }
                true
            }
            Ok(_) => false,
            Err(error) => {
                self.local.warning = Some(format!("Clipboard capture failed: {error}"));
                false
            }
        }
    }

    fn refresh_clipboard_ui(&mut self) {
        self.rebuild_feature_providers();
        if self.active_feature_kind() == Some(FeatureKind::Clipboard) {
            let query = self.feature_edit.text.clone();
            self.refresh_clipboard_rows(&query);
        }
    }

    pub(crate) fn stop_ocr_worker(&mut self) {
        if let Some(worker) = self.local.ocr_worker.as_mut() {
            worker.cancel();
        }
    }

    /// Whether OCR still has pending or active work worth polling for.
    pub(crate) fn ocr_work_pending(&self) -> bool {
        if !self.local.clipboard_settings.ocr_enabled {
            return false;
        }
        self.local
            .ocr_worker
            .as_ref()
            .is_some_and(|worker| !worker.is_idle())
            || self
                .local
                .clipboard
                .as_ref()
                .is_some_and(|service| !service.pending_ocr_ids().is_empty())
    }

    /// Drain completed OCR results and start the next pending job, one at a
    /// time, on the background worker. Returns true when the clipboard state
    /// changed and the UI needs a refresh.
    pub(crate) fn poll_ocr(&mut self) -> bool {
        if !self.local.clipboard_settings.ocr_enabled {
            if self
                .local
                .ocr_worker
                .as_ref()
                .is_some_and(|worker| !worker.is_idle())
            {
                self.stop_ocr_worker();
            }
            return false;
        }
        if self.local.clipboard.is_none() {
            return false;
        }
        if self.local.ocr_worker.is_none() {
            self.local.ocr_worker = crate::ocr_worker::OcrWorker::new();
        }
        if self.local.ocr_worker.is_none() {
            return false;
        }
        let mut changed = false;
        let generation = self
            .local
            .ocr_worker
            .as_ref()
            .map(|worker| worker.generation())
            .unwrap_or(0);
        let completions = self
            .local
            .ocr_worker
            .as_ref()
            .map(|worker| worker.take_completions())
            .unwrap_or_default();
        for completion in completions {
            if completion.generation != generation {
                continue;
            }
            if let Some(worker) = self.local.ocr_worker.as_mut() {
                worker.active = None;
            }
            let error_text = completion.result.as_ref().err().map(ToString::to_string);
            let now = unix_now();
            let completed = self
                .local
                .clipboard
                .as_mut()
                .map(|service| {
                    service.complete_ocr(
                        completion.item_id,
                        completion.token,
                        completion.result,
                        now,
                    )
                })
                .unwrap_or(Ok(None));
            if let Ok(Some(_)) = completed {
                changed = true;
                if let Some(error) = error_text {
                    self.local.ocr_errors.insert(completion.item_id, error);
                } else {
                    self.local.ocr_errors.remove(&completion.item_id);
                }
            }
        }
        let idle = self
            .local
            .ocr_worker
            .as_ref()
            .is_some_and(|worker| worker.is_idle());
        if idle {
            let mut next_job = None;
            let mut mark_failed = None;
            let mut error_for = None;
            if let Some(service) = self.local.clipboard.as_mut() {
                let state = service.state();
                if !state.locked && !state.private_mode {
                    let pending = service.pending_ocr_ids();
                    if let Some(id) = pending.first().copied() {
                        match service.prepare_ocr_job(id) {
                            Ok(Some(job)) => next_job = Some(job),
                            Ok(None) => mark_failed = Some(id),
                            Err(error) => {
                                error_for = Some((id, error.to_string()));
                                mark_failed = Some(id);
                            }
                        }
                    }
                }
            }
            if let Some((id, error)) = error_for {
                self.local.ocr_errors.insert(id, error);
                changed = true;
            }
            if let Some(id) = mark_failed {
                self.local.ocr_errors.insert(
                    id,
                    "OCR input is not readable or no longer available".to_owned(),
                );
                if let Some(service) = self.local.clipboard.as_mut()
                    && service.mark_ocr_failed(id).unwrap_or(false)
                {
                    changed = true;
                }
            }
            if let Some(job) = next_job
                && let Some(worker) = self.local.ocr_worker.as_mut()
            {
                worker.submit(job);
            }
        }
        if changed {
            self.refresh_clipboard_ui();
        }
        changed
    }

    pub(crate) fn open_clipboard_shortcut(&mut self, tx: &mut Tx) {
        if self.setup.is_some() || self.local.clipboard_edit.is_some() {
            return;
        }
        if !self.visible {
            self.summon(tx);
        }
        self.enter_feature(FeatureKind::Clipboard, "", tx);
        self.handle.focus();
    }

    /// Switches into a feature surface without requesting focus (used by headless scenes).
    pub(crate) fn enter_feature_state(&mut self, kind: FeatureKind, query: &str) {
        self.panel = None;
        self.detail = None;
        self.setup = None;
        self.local.clipboard_menu = None;
        self.local.clipboard_type_open = false;
        self.local.feature_menu = None;
        if self.camera_active() {
            self.leave_feature_mode();
        }
        self.ensure_local_services();
        self.rebuild_feature_providers();
        let catalog = kind == FeatureKind::Windows && is_window_catalog(&self.query.text);
        self.local.mode = Some(self.open_feature_mode(kind, catalog));
        if kind == FeatureKind::Windows && catalog {
            self.update_window_catalog();
        }
        self.feature_edit = TextEdit::new(query);
        self.query.replace_text("");
        self.engine.set_query("");
        self.emoji_query = None;
        if kind == FeatureKind::Clipboard {
            self.refresh_clipboard_rows(query);
        } else if kind == FeatureKind::Extensions {
            self.refresh_extension_mode(query.to_owned());
        } else if let Some(mode) = self.local.mode.as_mut() {
            mode.set_query(query);
        }
    }

    pub(crate) fn enter_feature(&mut self, kind: FeatureKind, query: &str, tx: &mut Tx) {
        self.panel = None;
        self.detail = None;
        self.local.clipboard_menu = None;
        self.local.clipboard_type_open = false;
        self.local.feature_menu = None;
        if self.camera_active() {
            self.leave_feature_mode();
        }
        self.ensure_local_services();
        self.rebuild_feature_providers();
        let catalog = kind == FeatureKind::Windows && is_window_catalog(&self.query.text);
        self.local.mode = Some(self.open_feature_mode(kind, catalog));
        if kind == FeatureKind::Windows {
            if catalog {
                self.update_window_catalog();
            } else {
                self.refresh_windows();
            }
        }
        self.feature_edit = TextEdit::new(query);
        self.feature_edit.focused = true;
        self.query.focused = false;
        self.query.replace_text("");
        self.engine.set_query("");
        self.emoji_query = None;
        self.status = format!("{} · {}", kind.prefix(), kind.placeholder(catalog));
        if kind == FeatureKind::Clipboard {
            self.refresh_clipboard_rows(query);
        } else if kind == FeatureKind::Extensions {
            self.refresh_extension_mode(query.to_owned());
        } else if let Some(mode) = self.local.mode.as_mut() {
            mode.set_query(query);
        }
        tx.focus("feature-search", false);
        self.sync_window_height(tx);
    }

    pub(crate) fn leave_feature(&mut self, tx: &mut Tx) {
        self.close_quick_look();
        self.leave_feature_mode();
        self.feature_edit = TextEdit::new("");
        self.query = TextEdit::new("");
        self.query.focused = true;
        self.engine.set_query("");
        self.emoji_query = None;
        tx.focus("search", false);
        self.sync_window_height(tx);
    }

    pub(crate) fn sequential_clipboard_paste(&mut self, tx: &mut Tx) {
        self.ensure_local_services();
        let now = unix_now();
        let next = self
            .local
            .clipboard
            .as_mut()
            .and_then(|service| service.sequential_next(now));
        if let Some(id) = next {
            self.clipboard_copy_action(id, true, tx);
        } else {
            let has_items = self
                .local
                .clipboard
                .as_ref()
                .is_some_and(|service| !service.items().is_empty());
            self.status = if has_items {
                "Nothing left to paste".to_owned()
            } else {
                "No clipboard entries to paste sequentially".to_owned()
            };
        }
    }

    pub(crate) fn selected_clipboard_id(&self) -> Option<u64> {
        match self.local.mode.as_ref() {
            Some(FeatureMode::Clipboard(mode)) => mode.selected().map(|row| row.id),
            _ => None,
        }
    }

    pub(crate) fn open_clipboard_editor(&mut self) {
        let Some(id) = self.selected_clipboard_id() else {
            return;
        };
        let Some(service) = self.local.clipboard.as_mut() else {
            return;
        };
        match service.store_mut().decrypt_item(id) {
            Ok(item) => match &item.content {
                ClipboardContent::Text(text) => {
                    self.local.clipboard_edit = Some(ClipboardEditState {
                        id,
                        edit: TextEdit::new(text.clone()),
                        error: None,
                    });
                }
                _ => {
                    self.status = "Only text clipboard items can be edited".to_owned();
                }
            },
            Err(error) => {
                self.status = format!("Preview unavailable: {error}");
            }
        }
    }

    pub(crate) fn save_clipboard_editor(&mut self) -> bool {
        let Some(mut edit) = self.local.clipboard_edit.take() else {
            return false;
        };
        let text = edit.edit.text.clone();
        if text.trim().is_empty() {
            edit.error = Some("Clipboard text cannot be empty.".to_owned());
            self.local.clipboard_edit = Some(edit);
            return false;
        }
        let Some(service) = self.local.clipboard.as_mut() else {
            return false;
        };
        match service.edit_text(edit.id, &text, unix_now()) {
            Ok(_) => {
                service.expect_replayed_text(&text);
                match self.write_clipboard(&ClipboardContent::Text(text.clone())) {
                    Ok(()) => self.status = "Clipboard item updated".to_owned(),
                    Err(error) => {
                        self.status = format!("Clipboard item updated, copy failed: {error}")
                    }
                }
                let query = self.feature_edit.text.clone();
                self.refresh_clipboard_rows(&query);
                self.rebuild_feature_providers();
                true
            }
            Err(error) => {
                edit.error = Some(error.to_string());
                self.local.clipboard_edit = Some(edit);
                false
            }
        }
    }

    pub(crate) fn confirm_clipboard_action(&mut self, confirmed: bool) {
        let Some(action) = self.local.clipboard_confirm.take() else {
            return;
        };
        if !confirmed {
            return;
        }
        let Some(service) = self.local.clipboard.as_mut() else {
            return;
        };
        // Both Clear History and Delete All preserve pinned items, matching
        // the pinned-entry protection users expect from both actions.
        let outcome = match action {
            ClipboardConfirm::ClearHistory | ClipboardConfirm::DeleteAll => service.clear_history(),
        };
        match outcome {
            Ok(_) => {
                self.status = "Clipboard history cleared".to_owned();
                self.local.drag_cache.clear();
                self.local.ocr_errors.clear();
                let query = self.feature_edit.text.clone();
                self.refresh_clipboard_rows(&query);
                self.rebuild_feature_providers();
            }
            Err(error) => self.status = format!("Clipboard action failed: {error}"),
        }
    }

    fn clipboard_item_content(&mut self, id: u64) -> Result<ClipboardContent, String> {
        let service = self
            .local
            .clipboard
            .as_mut()
            .ok_or_else(|| "Clipboard history is unavailable".to_owned())?;
        service
            .store_mut()
            .decrypt_item(id)
            .map(|item| item.content)
            .map_err(|error| error.to_string())
    }

    fn expect_clipboard_replay(&mut self, content: &ClipboardContent) {
        self.ensure_local_services();
        if let Some(service) = self.local.clipboard.as_mut() {
            service.expect_replayed_content(content);
        }
    }

    fn show_clipboard_feedback(&mut self, message: String) {
        self.status = message.clone();
        if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
            mode.set_status(ClipboardStatus::Message(message));
        }
    }

    fn clipboard_ocr_text(&mut self, id: u64) -> Result<String, String> {
        let text = self
            .local
            .clipboard
            .as_mut()
            .and_then(|service| service.ocr_text(id).ok())
            .flatten();
        match text.filter(|value| !value.trim().is_empty()) {
            Some(text) => Ok(text),
            None => Err(self.no_text_message(id)),
        }
    }

    fn no_text_message(&self, id: u64) -> String {
        if let Some(error) = self.local.ocr_errors.get(&id) {
            return format!("No text found: {error}");
        }
        let status = self.local.clipboard.as_ref().and_then(|service| {
            service
                .items()
                .iter()
                .find(|item| item.id == id)
                .map(|item| item.ocr_status)
        });
        if !self.local.clipboard_settings.ocr_enabled {
            return "No text found — enable OCR in Clipboard settings".to_owned();
        }
        match status {
            Some(ansa_clipboard::OcrStatus::Pending) => {
                "No text found yet — OCR is still running".to_owned()
            }
            Some(ansa_clipboard::OcrStatus::Failed) => "No text found — OCR failed".to_owned(),
            _ => "No text found".to_owned(),
        }
    }

    fn plain_text_for(&mut self, id: u64) -> Result<String, String> {
        let content = self.clipboard_item_content(id)?;
        match &content {
            ClipboardContent::Text(text) => Ok(text.clone()),
            ClipboardContent::FileList(paths) => Ok(ansa_clipboard::format_paths_for_text_paste(
                paths,
                ansa_clipboard::PathStyle::native(),
            )),
            ClipboardContent::Image { .. } => self.clipboard_ocr_text(id),
        }
    }

    fn clipboard_file_paths(&mut self, id: u64) -> Result<Vec<String>, String> {
        match &self.clipboard_item_content(id)? {
            ClipboardContent::FileList(paths) => Ok(paths.clone()),
            _ => Err("This clipboard item is not a file entry".to_owned()),
        }
    }

    fn insertion_target_is_terminal(&self) -> bool {
        let Some(target) = self.local.insertion_target.as_ref() else {
            return false;
        };
        #[cfg(windows)]
        {
            ansa_platform_api::insertion::target_application_identifier(target).is_some_and(
                |identifier| ansa_clipboard::is_terminal_destination(Some(&identifier), None),
            )
        }
        #[cfg(not(windows))]
        {
            let _ = target;
            false
        }
    }

    fn run_clipboard_content_insertion(
        &mut self,
        content: &ClipboardContent,
        target: Option<InsertionTarget>,
        automatic: bool,
    ) -> Result<InsertionOutcome, String> {
        if automatic && let Some(target) = target {
            #[cfg(windows)]
            let mut host: Box<dyn ansa_clipboard::InsertionHost> = match self.native_hwnd() {
                Some(hwnd) => Box::new(
                    ansa_platform_windows::WindowsInsertionHost::new().with_clipboard_window(hwnd),
                ),
                None => ansa_platform_api::insertion::system_insertion_host(),
            };
            #[cfg(not(windows))]
            let mut host = ansa_platform_api::insertion::system_insertion_host();
            let config = InsertionConfig {
                automatic_enabled: true,
                allow_focus_request: true,
                allow_input_injection: true,
            };
            return Ok(ansa_clipboard::execute_insertion(
                host.as_mut(),
                &target,
                content,
                InsertionPolicy::Automatic,
                config,
            ));
        }
        self.write_clipboard(content)?;
        Ok(InsertionOutcome::Copied { sequence: 0 })
    }

    fn apply_clipboard_paste_outcome(
        &mut self,
        id: u64,
        outcome: Result<InsertionOutcome, String>,
        keep_open: bool,
        tx: &mut Tx,
        subject: &str,
    ) {
        match outcome {
            Ok(outcome) => {
                self.status = format_insertion_outcome(&outcome, subject);
                if let Some(service) = self.local.clipboard.as_mut() {
                    let _ = service.store_mut().record_copy(id, unix_now());
                }
                self.refresh_clipboard_ui();
                // Only dismiss when the paste is proven (Inserted) or the
                // copy-only path completed. Unverified/fallback/denied outcomes
                // stay visible with their honest status instead of pretending
                // the paste succeeded.
                let proven = matches!(
                    outcome,
                    InsertionOutcome::Inserted { .. } | InsertionOutcome::Copied { .. }
                );
                if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
                    mode.set_status(ClipboardStatus::Message(self.status.clone()));
                }
                if !keep_open && proven {
                    self.dismiss(true);
                }
            }
            Err(error) => self.show_clipboard_feedback(format!("Clipboard paste failed: {error}")),
        }
        let _ = tx;
    }

    pub(crate) fn clipboard_copy_action(&mut self, id: u64, close: bool, tx: &mut Tx) {
        let content = match self.clipboard_item_content(id) {
            Ok(content) => content,
            Err(error) => {
                self.show_clipboard_feedback(format!("Clipboard copy failed: {error}"));
                return;
            }
        };
        let copied = self.write_clipboard(&content);
        self.finish_clipboard_copy_as(
            id,
            copied,
            close,
            tx,
            "Clipboard item copied — paste manually",
        );
    }

    pub(crate) fn clipboard_copy_plain_text_action(&mut self, id: u64, close: bool, tx: &mut Tx) {
        let text = match self.plain_text_for(id) {
            Ok(text) => text,
            Err(message) => {
                self.show_clipboard_feedback(message);
                return;
            }
        };
        let copied = self.write_clipboard(&ClipboardContent::Text(text));
        self.finish_clipboard_copy_as(id, copied, close, tx, "Clipboard item copied as plain text");
    }

    pub(crate) fn clipboard_copy_text_action(&mut self, id: u64, close: bool, tx: &mut Tx) {
        let text = match self.clipboard_ocr_text(id) {
            Ok(text) => text,
            Err(message) => {
                self.show_clipboard_feedback(message);
                return;
            }
        };
        let copied = self.write_clipboard(&ClipboardContent::Text(text));
        self.finish_clipboard_copy_as(id, copied, close, tx, "Copied text from clipboard item");
    }

    pub(crate) fn clipboard_copy_path_action(&mut self, id: u64, tx: &mut Tx) {
        let paths = match self.clipboard_file_paths(id) {
            Ok(paths) => paths,
            Err(message) => {
                self.show_clipboard_feedback(message);
                return;
            }
        };
        let text = ansa_clipboard::format_paths_for_text_paste(
            &paths,
            ansa_clipboard::PathStyle::native(),
        );
        let copied = self.write_clipboard(&ClipboardContent::Text(text));
        self.finish_clipboard_copy_as(id, copied, false, tx, "Copied file path");
    }

    pub(crate) fn clipboard_open_file_action(&mut self, id: u64) {
        let paths = match self.clipboard_file_paths(id) {
            Ok(paths) => paths,
            Err(message) => {
                self.show_clipboard_feedback(message);
                return;
            }
        };
        if let Some(message) = ansa_clipboard::missing_files_message(&paths) {
            self.show_clipboard_feedback(message);
            return;
        }
        let Some(path) = paths.first() else {
            self.show_clipboard_feedback("This clipboard item has no file paths".to_owned());
            return;
        };
        match ansa_platform_api::open_path(path) {
            Ok(()) => {
                self.status = format!("Opened {path}");
                self.dismiss(true);
            }
            Err(error) => self.show_clipboard_feedback(format!("Open failed: {error}")),
        }
    }

    pub(crate) fn clipboard_show_file_action(&mut self, id: u64) {
        let paths = match self.clipboard_file_paths(id) {
            Ok(paths) => paths,
            Err(message) => {
                self.show_clipboard_feedback(message);
                return;
            }
        };
        if let Some(message) = ansa_clipboard::missing_files_message(&paths) {
            self.show_clipboard_feedback(message);
            return;
        }
        let Some(path) = paths.first() else {
            self.show_clipboard_feedback("This clipboard item has no file paths".to_owned());
            return;
        };
        match ansa_platform_api::reveal_in_file_manager(path) {
            Ok(()) => {
                self.status = format!("Revealed {path}");
                self.dismiss(true);
            }
            Err(error) => self.show_clipboard_feedback(format!("Show in folder failed: {error}")),
        }
    }

    pub(crate) fn move_clipboard_pin(&mut self, id: u64, delta: i32) {
        let pinned: Vec<u64> = self
            .local
            .clipboard
            .as_ref()
            .map(|service| {
                let mut pins: Vec<(u64, u64)> = service
                    .items()
                    .iter()
                    .filter(|item| item.pinned)
                    .map(|item| (item.pin_order.unwrap_or(u64::MAX), item.id))
                    .collect();
                pins.sort_by_key(|(order, _)| *order);
                pins.into_iter().map(|(_, id)| id).collect()
            })
            .unwrap_or_default();
        let Some(position) = pinned.iter().position(|candidate| *candidate == id) else {
            self.show_clipboard_feedback("Pin the item before reordering it".to_owned());
            return;
        };
        let target =
            (position as i32 + delta).clamp(0, pinned.len().saturating_sub(1) as i32) as usize;
        if target == position {
            return;
        }
        let reordered = self
            .local
            .clipboard
            .as_mut()
            .and_then(|service| service.reorder_pinned(id, target).ok())
            .unwrap_or(false);
        if reordered {
            self.status = "Pinned order updated".to_owned();
            self.refresh_clipboard_ui();
        }
    }

    pub(crate) fn quick_paste_pinned(&mut self, index: usize, tx: &mut Tx) {
        let id = match self.local.mode.as_ref() {
            Some(FeatureMode::Clipboard(mode)) => mode.pinned_rows().get(index).map(|row| row.id),
            _ => None,
        };
        match id {
            Some(id) => self.clipboard_paste_action(id, false, tx),
            None => self
                .show_clipboard_feedback("No pinned clipboard item for that shortcut".to_owned()),
        }
    }

    pub(crate) fn clipboard_paste_action(&mut self, id: u64, keep_open: bool, tx: &mut Tx) {
        let content = match self.clipboard_item_content(id) {
            Ok(content) => content,
            Err(error) => {
                self.show_clipboard_feedback(format!("Clipboard paste failed: {error}"));
                return;
            }
        };
        let terminal = self.insertion_target_is_terminal();
        let paste_content = match &content {
            ClipboardContent::Text(text) => ClipboardContent::Text(text.clone()),
            ClipboardContent::FileList(paths) => {
                if let Some(message) = ansa_clipboard::missing_files_message(paths) {
                    self.show_clipboard_feedback(message);
                    return;
                }
                if terminal {
                    ClipboardContent::Text(ansa_clipboard::format_paths_for_text_paste(
                        paths,
                        ansa_clipboard::PathStyle::native(),
                    ))
                } else {
                    ClipboardContent::FileList(paths.clone())
                }
            }
            ClipboardContent::Image {
                bytes,
                encoding,
                width,
                height,
            } => {
                if terminal {
                    match ansa_clipboard::prepare_terminal_image(&content) {
                        Ok(Some(file)) => ClipboardContent::Text(file.display_path()),
                        Ok(None) => {
                            self.show_clipboard_feedback(
                                "The clipboard image could not be prepared for the terminal"
                                    .to_owned(),
                            );
                            return;
                        }
                        Err(error) => {
                            self.show_clipboard_feedback(format!(
                                "Clipboard image path failed: {error}"
                            ));
                            return;
                        }
                    }
                } else {
                    ClipboardContent::Image {
                        bytes: bytes.clone(),
                        encoding: *encoding,
                        width: *width,
                        height: *height,
                    }
                }
            }
        };
        self.expect_clipboard_replay(&paste_content);
        let target = self.local.insertion_target.clone();
        let outcome = self.run_clipboard_content_insertion(&paste_content, target, true);
        self.apply_clipboard_paste_outcome(id, outcome, keep_open, tx, "Clipboard item");
    }

    pub(crate) fn clipboard_paste_plain_text_action(
        &mut self,
        id: u64,
        keep_open: bool,
        tx: &mut Tx,
    ) {
        let text = match self.plain_text_for(id) {
            Ok(text) => text,
            Err(message) => {
                self.show_clipboard_feedback(message);
                return;
            }
        };
        self.expect_clipboard_replay(&ClipboardContent::Text(text.clone()));
        let target = self.local.insertion_target.clone();
        let outcome = run_insertion_paste(text, target, true, self.native_hwnd());
        self.apply_clipboard_paste_outcome(id, outcome, keep_open, tx, "Clipboard text");
    }

    fn finish_clipboard_copy_as(
        &mut self,
        id: u64,
        copied: Result<(), String>,
        close: bool,
        tx: &mut Tx,
        message: &str,
    ) {
        match copied {
            Ok(()) => {
                if let Some(service) = self.local.clipboard.as_mut() {
                    let _ = service.store_mut().record_copy(id, unix_now());
                }
                self.status = message.to_owned();
                let query = self.feature_edit.text.clone();
                self.refresh_clipboard_rows(&query);
                self.rebuild_feature_providers();
                if let Ok(command_id) = CommandId::from_parts("clipboard", id.to_string()) {
                    self.record_use(&command_id);
                }
                if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
                    mode.set_status(ClipboardStatus::Message(self.status.clone()));
                }
                if close {
                    self.dismiss(true);
                }
            }
            Err(error) => {
                self.status = format!("Clipboard copy failed: {error}");
                if let Some(FeatureMode::Clipboard(mode)) = self.local.mode.as_mut() {
                    mode.set_status(ClipboardStatus::Message(self.status.clone()));
                }
            }
        }
        let _ = tx;
    }

    pub(crate) fn activate_clipboard(&mut self, tx: &mut Tx) {
        let query = self.feature_edit.text.trim().to_ascii_lowercase();
        match query.as_str() {
            "clear" | "clear history" => {
                self.local.clipboard_confirm = Some(ClipboardConfirm::ClearHistory);
                return;
            }
            "delete all" => {
                self.local.clipboard_confirm = Some(ClipboardConfirm::DeleteAll);
                return;
            }
            "edit" => {
                self.open_clipboard_editor();
                return;
            }
            "sequential" | "paste sequentially" => {
                self.sequential_clipboard_paste(tx);
                return;
            }
            "pause" | "resume" => {
                let paused = query == "pause";
                if let Some(service) = self.local.clipboard.as_mut() {
                    service.set_paused(paused);
                }
                self.persist_clipboard_flag(SettingKey::ClipboardPaused, paused);
                self.status = if paused {
                    "Clipboard capture paused"
                } else {
                    "Clipboard capture resumed"
                }
                .to_owned();
                let query = self.feature_edit.text.clone();
                self.refresh_clipboard_rows(&query);
                self.rebuild_feature_providers();
                return;
            }
            "private on" | "private off" => {
                let private = query.ends_with("on");
                if let Some(service) = self.local.clipboard.as_mut() {
                    service.set_private_mode(private);
                }
                self.persist_clipboard_flag(SettingKey::ClipboardPrivate, private);
                self.status = if private {
                    "Private mode on: history search is gated"
                } else {
                    "Private mode off"
                }
                .to_owned();
                let query = self.feature_edit.text.clone();
                self.refresh_clipboard_rows(&query);
                self.rebuild_feature_providers();
                return;
            }
            "pin" | "unpin" => {
                let id = self.selected_clipboard_id();
                if let Some(id) = id {
                    let pinned = query == "pin";
                    let changed = self
                        .local
                        .clipboard
                        .as_mut()
                        .and_then(|service| service.pin_at(id, pinned, unix_now()).ok())
                        .unwrap_or(false);
                    self.status = if changed {
                        format!(
                            "Clipboard item {id} {}",
                            if pinned { "pinned" } else { "unpinned" }
                        )
                    } else {
                        format!("Clipboard item {id} was not found")
                    };
                    let q = self.feature_edit.text.clone();
                    self.refresh_clipboard_rows(&q);
                    self.rebuild_feature_providers();
                }
                return;
            }
            "delete" => {
                if let Some(id) = self.selected_clipboard_id() {
                    self.delete_clipboard_item(id);
                    let q = self.feature_edit.text.clone();
                    self.refresh_clipboard_rows(&q);
                    self.rebuild_feature_providers();
                }
                return;
            }
            _ => {}
        }
        if let Some(rest) = query.strip_prefix("delete ")
            && let Ok(id) = rest.trim().parse::<u64>()
        {
            self.delete_clipboard_item(id);
            let q = self.feature_edit.text.clone();
            self.refresh_clipboard_rows(&q);
            self.rebuild_feature_providers();
            return;
        }
        let Some(id) = self.selected_clipboard_id() else {
            self.status = "Select a clipboard item first".to_owned();
            return;
        };
        match self.local.clipboard_settings.default_action {
            ClipboardActivationAction::Paste => self.clipboard_paste_action(id, false, tx),
            ClipboardActivationAction::Copy => self.clipboard_copy_action(id, true, tx),
            ClipboardActivationAction::PlainText => {
                self.clipboard_paste_plain_text_action(id, false, tx)
            }
        }
    }

    /// Secondary activation for Ctrl+Enter: swaps copy and paste relative to
    /// the configured default action.
    pub(crate) fn activate_clipboard_secondary(&mut self, tx: &mut Tx) {
        if !self.feature_edit.text.trim().is_empty() {
            self.activate_clipboard(tx);
            return;
        }
        let Some(id) = self.selected_clipboard_id() else {
            self.status = "Select a clipboard item first".to_owned();
            return;
        };
        match self.local.clipboard_settings.default_action {
            ClipboardActivationAction::Paste | ClipboardActivationAction::PlainText => {
                self.clipboard_copy_action(id, true, tx)
            }
            ClipboardActivationAction::Copy => self.clipboard_paste_action(id, false, tx),
        }
    }

    pub(crate) fn delete_clipboard_item(&mut self, id: u64) {
        let deleted = self
            .local
            .clipboard
            .as_mut()
            .and_then(|service| service.delete(id).ok())
            .unwrap_or(false);
        self.local.image_cache.remove(&id);
        self.local.drag_cache.remove(&id);
        self.local.ocr_errors.remove(&id);
        self.status = if deleted {
            format!("Deleted clipboard item {id}")
        } else {
            format!("Clipboard item {id} was not found")
        };
    }

    fn persist_clipboard_flag(&self, key: SettingKey, value: bool) {
        if let Some(driver) = self.driver.as_ref() {
            let revision = driver
                .get_setting(key)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision);
            let _ = driver.set_setting(key, &SettingValue::Bool(value), revision);
        }
    }

    pub(crate) fn set_clipboard_setting(
        &mut self,
        key: SettingKey,
        value: SettingValue,
    ) -> Result<(), String> {
        let driver = self
            .driver
            .as_ref()
            .ok_or_else(|| "Storage is unavailable".to_owned())?;
        let revision = driver
            .get_setting(key)
            .ok()
            .flatten()
            .and_then(|snapshot| snapshot.revision);
        driver
            .set_setting(key, &value, revision)
            .map_err(|error| format!("Could not save clipboard setting: {error}"))?;
        if key == SettingKey::ClipboardOcrEnabled && matches!(&value, SettingValue::Bool(false)) {
            self.stop_ocr_worker();
        }
        match (key, value) {
            (SettingKey::ClipboardEnabled, SettingValue::Bool(enabled)) => {
                self.local.clipboard_settings.enabled = enabled;
            }
            (SettingKey::ClipboardHistoryShortcut, SettingValue::Hotkey(text)) => {
                self.local.clipboard_settings.history_shortcut = text;
            }
            (SettingKey::ClipboardSequentialShortcut, SettingValue::Hotkey(text)) => {
                self.local.clipboard_settings.sequential_shortcut = text;
            }
            (SettingKey::ClipboardDefaultAction, SettingValue::ClipboardActivation(action)) => {
                self.local.clipboard_settings.default_action = action;
            }
            (SettingKey::ClipboardRetention, SettingValue::ClipboardRetention(preset)) => {
                self.local.clipboard_settings.retention = preset;
            }
            (SettingKey::ClipboardExcludedApps, SettingValue::ClipboardExcludedApps(apps)) => {
                self.local.clipboard_settings.excluded_apps = apps;
            }
            (SettingKey::ClipboardOcrEnabled, SettingValue::Bool(enabled)) => {
                self.local.clipboard_settings.ocr_enabled = enabled;
            }
            _ => {}
        }
        let policy = self.local.clipboard_settings.policy(unix_now());
        if let Some(service) = self.local.clipboard.as_mut() {
            let _ = service.update_policy(policy, unix_now());
        }
        let query = self.feature_edit.text.clone();
        self.refresh_clipboard_rows(&query);
        self.rebuild_feature_providers();
        Ok(())
    }

    pub(crate) fn close_quick_look(&mut self) {
        if let Some(mut state) = self.local.quick_look.take()
            && let Some(media) = state.media.take()
        {
            media.player.pause();
        }
    }

    pub(crate) fn open_quick_look(&mut self) {
        let Some(row) = (match self.local.mode.as_ref() {
            Some(FeatureMode::Clipboard(mode)) => mode.selected().cloned(),
            _ => None,
        }) else {
            self.show_clipboard_feedback("Select a clipboard item first".to_owned());
            return;
        };
        let content = match self.clipboard_item_content(row.id) {
            Ok(content) => content,
            Err(error) => {
                self.show_clipboard_feedback(format!("Quick Look failed: {error}"));
                return;
            }
        };
        let mut state = QuickLookState {
            title: row.label.clone(),
            kind: row.kind,
            text: None,
            image: None,
            media: None,
            note: None,
        };
        match &content {
            ClipboardContent::Text(text) => {
                state.text = Some(text.clone());
            }
            ClipboardContent::FileList(paths) => {
                state.text = Some(paths.join("\n"));
                if let Some(first) = paths.first()
                    && let Some(name) = std::path::Path::new(first)
                        .file_name()
                        .and_then(|name| name.to_str())
                {
                    state.title = name.to_owned();
                }
                match paths
                    .iter()
                    .find(|path| std::path::Path::new(path).exists())
                {
                    Some(path) => {
                        let is_directory = std::path::Path::new(path)
                            .metadata()
                            .is_ok_and(|meta| meta.is_dir());
                        match file_preview_kind(path, is_directory) {
                            "Image" => match image::open(path) {
                                Ok(image) => {
                                    let rgba = image.to_rgba8();
                                    let (width, height) = rgba.dimensions();
                                    state.image = Some(Arc::new(rune::Pixels::from_rgba(
                                        width,
                                        height,
                                        rgba.into_raw(),
                                    )));
                                }
                                Err(error) => {
                                    state.note = Some(format!("Image preview failed: {error}"));
                                }
                            },
                            "Audio" | "Video" => {
                                let is_audio = file_preview_kind(path, false) == "Audio";
                                let source: rune::MediaSource = path.clone().into();
                                let player = if is_audio {
                                    rune::Player::audio(source)
                                } else {
                                    rune::Player::new(source)
                                };
                                player.play();
                                state.media = Some(QuickLookMedia {
                                    player,
                                    path: path.clone(),
                                    is_audio,
                                });
                            }
                            _ => {}
                        }
                    }
                    None => {
                        state.note = Some("File is no longer available".to_owned());
                    }
                }
            }
            ClipboardContent::Image { .. } => {
                if let Some(png) = content.to_png_bytes()
                    && let ImagePreview::Ready(pixels) = self.decode_image_preview(row.id, &png)
                {
                    state.image = Some(pixels);
                }
                state.text = self
                    .local
                    .clipboard
                    .as_mut()
                    .and_then(|service| service.ocr_text(row.id).ok())
                    .flatten()
                    .map(|value| value.chars().take(32 * 1024).collect::<String>());
            }
        }
        self.local.quick_look = Some(state);
    }

    pub(crate) fn quick_look_toggle_playback(&mut self) -> bool {
        let Some(state) = self.local.quick_look.as_mut() else {
            return false;
        };
        let Some(media) = state.media.as_mut() else {
            return false;
        };
        if media.player.is_playing() {
            media.player.pause();
        } else {
            media.player.play();
        }
        true
    }

    pub(crate) fn quick_look_has_media(&self) -> bool {
        self.local
            .quick_look
            .as_ref()
            .is_some_and(|state| state.media.is_some())
    }

    pub(crate) fn add_excluded_application_path(&mut self, path: &str) {
        let path_ref = std::path::Path::new(path);
        let raw = path_ref
            .file_stem()
            .or_else(|| path_ref.file_name())
            .and_then(|name| name.to_str())
            .map(str::trim)
            .unwrap_or_default();
        if raw.is_empty() {
            self.status = "Choose an application to exclude".to_owned();
            return;
        }
        let id = raw.to_owned();
        let name = raw.to_owned();
        let mut apps = self.local.clipboard_settings.excluded_apps.clone();
        if apps.iter().any(|app| app.id.eq_ignore_ascii_case(&id)) {
            self.status = format!("{name} is already excluded from clipboard capture");
            return;
        }
        if apps.len() >= 64 {
            self.status = "At most 64 applications can be excluded".to_owned();
            return;
        }
        apps.push(ExcludedApplication {
            id,
            name: name.clone(),
        });
        match self.set_clipboard_setting(
            SettingKey::ClipboardExcludedApps,
            SettingValue::ClipboardExcludedApps(apps),
        ) {
            Ok(()) => self.status = format!("Excluded {name} from clipboard capture"),
            Err(error) => self.status = error,
        }
    }

    pub(crate) fn form_open(&self) -> bool {
        self.local.form.is_some()
    }

    pub(crate) fn form_begin_edit(&mut self, snippet: bool, duplicate: bool) {
        let id = match self.local.mode.as_ref() {
            Some(FeatureMode::Snippets(mode)) if snippet => {
                mode.selected_row().map(|row| row.id.clone())
            }
            Some(FeatureMode::Scripts(mode)) if !snippet => {
                mode.selected_row().map(|row| row.id.clone())
            }
            _ => None,
        };
        if id.is_none() && !duplicate {
            self.status = "Select a row first".to_owned();
            return;
        }
        if snippet {
            let row = match self.local.mode.as_ref() {
                Some(FeatureMode::Snippets(mode)) => mode.selected_row().cloned(),
                _ => None,
            };
            let Some(row) = row else { return };
            let name = if duplicate {
                duplicate_name(&row.name, ansa_snippets::MAX_NAME_CHARS)
            } else {
                row.name.clone()
            };
            let form = FeatureForm::new(
                FormKind::Snippet {
                    id: if duplicate {
                        None
                    } else {
                        Some(row.id.clone())
                    },
                    duplicate,
                },
                vec![
                    name,
                    row.keyword.unwrap_or_default(),
                    row.tags.join(", "),
                    row.body.clone(),
                ],
                data_first_focus(true, duplicate),
            );
            self.local.form = Some(form);
        } else {
            let row = match self.local.mode.as_ref() {
                Some(FeatureMode::Scripts(mode)) => mode.selected_row().cloned(),
                _ => None,
            };
            let Some(row) = row else { return };
            let name = if duplicate {
                duplicate_name(&row.name, ansa_scripts::MAX_NAME_CHARS)
            } else {
                row.name.clone()
            };
            let form = FeatureForm::new(
                FormKind::Script {
                    id: if duplicate {
                        None
                    } else {
                        Some(row.id.clone())
                    },
                    duplicate,
                },
                vec![
                    name,
                    row.keyword.unwrap_or_default(),
                    row.program,
                    quote_arguments(&row.args),
                    row.cwd.unwrap_or_default(),
                    row.description,
                ],
                data_first_focus(false, duplicate),
            );
            self.local.form = Some(form);
        }
    }

    pub(crate) fn form_begin_new(&mut self, snippet: bool) {
        if snippet {
            self.local.form = Some(FeatureForm::new(
                FormKind::Snippet {
                    id: None,
                    duplicate: false,
                },
                vec![String::new(), String::new(), String::new(), String::new()],
                0,
            ));
        } else {
            self.local.form = Some(FeatureForm::new(
                FormKind::Script {
                    id: None,
                    duplicate: false,
                },
                vec![
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                    String::new(),
                ],
                2,
            ));
        }
    }

    pub(crate) fn close_form(&mut self) {
        self.local.form = None;
        self.local.form_menu = None;
    }

    pub(crate) fn save_form(&mut self) -> bool {
        let Some(form) = self.local.form.as_ref() else {
            return false;
        };
        if let Some((field, message)) = form.validation() {
            if let Some(form) = self.local.form.as_mut() {
                form.error = Some(message);
                form.error_field = Some(field);
            }
            return false;
        }
        let kind = form.kind.clone();
        let values = form.values();
        let tags = form.effective_tags();
        let mut error = None;
        let result = match &kind {
            FormKind::Snippet { id, .. } => {
                let body = values[3].clone();
                let keyword = {
                    let trimmed = values[1].trim();
                    (!trimmed.is_empty()).then(|| trimmed.to_owned())
                };
                let name = values[0].trim().to_owned();
                let driver = self.driver.as_ref();
                match (self.local.snippets.as_mut(), driver) {
                    (Some(service), Some(driver)) => match id {
                        Some(id) => {
                            SnippetId::parse(id)
                                .map_err(|e| e.to_string())
                                .and_then(|id| {
                                    service
                                        .update(
                                            driver,
                                            &id,
                                            &name,
                                            keyword.clone(),
                                            &body,
                                            &tags,
                                            unix_now(),
                                        )
                                        .map(|_| ())
                                        .map_err(|e| e.to_string())
                                })
                        }
                        None => service
                            .create(driver, &name, keyword, &body, &tags, unix_now())
                            .map(|_| ())
                            .map_err(|e| e.to_string()),
                    },
                    _ => Err("Snippet storage is unavailable".to_owned()),
                }
            }
            FormKind::Script { id, .. } => {
                let args = match split_arguments(&values[3]) {
                    Ok(args) => args,
                    Err(reason) => {
                        if let Some(form) = self.local.form.as_mut() {
                            form.error = Some(reason.to_owned());
                            form.error_field = Some(3);
                        }
                        return false;
                    }
                };
                let keyword = {
                    let trimmed = values[1].trim();
                    (!trimmed.is_empty()).then(|| trimmed.to_owned())
                };
                let cwd = {
                    let trimmed = values[4].trim();
                    (!trimmed.is_empty()).then(|| PathBuf::from(trimmed))
                };
                let driver = self.driver.as_ref();
                match (self.local.scripts.as_mut(), driver) {
                    (Some(service), Some(driver)) => {
                        let name = values[0].trim().to_owned();
                        let program = values[2].trim().to_owned();
                        let description = values[5].trim().to_owned();
                        if let Some(id) = id {
                            match ScriptId::new(id.clone()) {
                                Ok(script_id) => service
                                    .library()
                                    .get(&script_id)
                                    .cloned()
                                    .ok_or_else(|| "Script was not found".to_owned())
                                    .and_then(|existing| {
                                        let mut script = existing;
                                        script.name = name;
                                        script.keyword = keyword;
                                        script.program = program;
                                        script.args = args;
                                        script.cwd = cwd;
                                        script.description = description;
                                        service
                                            .update(driver, script)
                                            .map(|_| ())
                                            .map_err(|e| e.to_string())
                                    }),
                                Err(error) => Err(error.to_string()),
                            }
                        } else {
                            service
                                .create_with(
                                    driver,
                                    &name,
                                    keyword,
                                    &program,
                                    args,
                                    cwd,
                                    &description,
                                    unix_now(),
                                )
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        }
                    }
                    _ => Err("Script storage is unavailable".to_owned()),
                }
            }
        };
        if let Err(reason) = result {
            error = Some(reason);
        }
        if let Some(reason) = error {
            if let Some(form) = self.local.form.as_mut() {
                form.error = Some(reason);
            }
            return false;
        }
        self.local.form = None;
        self.refresh_snippet_mode();
        self.refresh_script_mode();
        self.rebuild_feature_providers();
        self.status = "Saved".to_owned();
        true
    }

    pub(crate) fn delete_selected_collection(&mut self) {
        let snippet = self.active_feature_kind() == Some(FeatureKind::Snippets);
        if snippet {
            let id = match self.local.mode.as_ref() {
                Some(FeatureMode::Snippets(mode)) => mode.selected_row().map(|row| row.id.clone()),
                _ => None,
            };
            let Some(id) = id else { return };
            let driver = self.driver.as_ref();
            let result = match (self.local.snippets.as_mut(), driver) {
                (Some(service), Some(driver)) => SnippetId::parse(&id)
                    .map_err(|e| e.to_string())
                    .and_then(|id| {
                        service
                            .delete(driver, &id)
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    }),
                _ => Err("Snippet storage is unavailable".to_owned()),
            };
            match result {
                Ok(()) => {
                    self.status = "Snippet deleted".to_owned();
                    self.refresh_snippet_mode();
                    self.rebuild_feature_providers();
                }
                Err(error) => self.status = error,
            }
        } else {
            let id = match self.local.mode.as_ref() {
                Some(FeatureMode::Scripts(mode)) => mode.selected_row().map(|row| row.id.clone()),
                _ => None,
            };
            let Some(id) = id else { return };
            let driver = self.driver.as_ref();
            let result = match (self.local.scripts.as_mut(), driver) {
                (Some(service), Some(driver)) => {
                    ScriptId::new(id).map_err(|e| e.to_string()).and_then(|id| {
                        service
                            .delete(driver, &id)
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    })
                }
                _ => Err("Script storage is unavailable".to_owned()),
            };
            match result {
                Ok(()) => {
                    self.status = "Script deleted".to_owned();
                    self.refresh_script_mode();
                    self.rebuild_feature_providers();
                }
                Err(error) => self.status = error,
            }
        }
    }

    pub(crate) fn refresh_snippet_mode(&mut self) {
        if let Some(service) = self.local.snippets.as_ref()
            && let Some(FeatureMode::Snippets(mode)) = self.local.mode.as_mut()
        {
            mode.refresh(snippet_rows(service.library()));
        }
    }

    pub(crate) fn refresh_script_mode(&mut self) {
        if let Some(service) = self.local.scripts.as_ref()
            && let Some(FeatureMode::Scripts(mode)) = self.local.mode.as_mut()
        {
            mode.replace_rows(script_rows(service.library()));
        }
    }

    pub(crate) fn activate_snippets(&mut self, tx: &mut Tx) {
        let query = self.feature_edit.text.trim().to_owned();
        if let Some(payload) = query.strip_prefix("new ") {
            self.create_snippet_quick(payload, tx);
            return;
        }
        if let Some(name) = query.strip_prefix("delete ") {
            self.delete_snippet_by_name(name.trim());
            return;
        }
        let intent = match self.local.mode.as_mut() {
            Some(FeatureMode::Snippets(mode)) if mode.all_rows().is_empty() && query.is_empty() => {
                self.form_begin_new(true);
                tx.focus("form-field-0", false);
                return;
            }
            Some(FeatureMode::Snippets(mode)) => mode.activate(),
            _ => None,
        };
        match intent {
            Some(SnippetIntent::Insert { id }) => self.snippet_action(&id, true, tx),
            Some(SnippetIntent::Copy { id }) => self.snippet_action(&id, false, tx),
            Some(SnippetIntent::Delete { id }) => self.delete_snippet_by_id(&id),
            Some(SnippetIntent::Create(_)) => self.form_begin_new(true),
            Some(SnippetIntent::Update { .. }) => {}
            None => self.status = "Select a snippet first".to_owned(),
        }
    }

    fn create_snippet_quick(&mut self, payload: &str, _tx: &mut Tx) {
        let Some((name, body)) = payload.split_once(':') else {
            self.status = "Type: new <name>: <snippet text>".to_owned();
            return;
        };
        let driver = self.driver.as_ref();
        let result = match (self.local.snippets.as_mut(), driver) {
            (Some(service), Some(driver)) => service
                .create(
                    driver,
                    name.trim(),
                    None,
                    body.trim(),
                    Vec::<String>::new(),
                    unix_now(),
                )
                .map(|_| ())
                .map_err(|e| e.to_string()),
            _ => Err("Snippet storage is unavailable".to_owned()),
        };
        match result {
            Ok(()) => {
                self.status = format!("Created snippet {name:?}");
                self.refresh_snippet_mode();
                self.rebuild_feature_providers();
                self.feature_edit = TextEdit::new("");
            }
            Err(error) => self.status = error,
        }
    }

    fn delete_snippet_by_name(&mut self, name: &str) {
        let id = self.local.snippets.as_ref().and_then(|service| {
            service
                .library()
                .iter()
                .find(|snippet| snippet.name().eq_ignore_ascii_case(name))
                .map(|snippet| snippet.id().as_str().to_owned())
        });
        if let Some(id) = id {
            self.delete_snippet_by_id(&id);
        } else {
            self.status = format!("No snippet named {name:?}");
        }
    }

    fn delete_snippet_by_id(&mut self, id: &str) {
        let driver = self.driver.as_ref();
        let result = match (self.local.snippets.as_mut(), driver) {
            (Some(service), Some(driver)) => SnippetId::parse(id)
                .map_err(|e| e.to_string())
                .and_then(|id| {
                    service
                        .delete(driver, &id)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                }),
            _ => Err("Snippet storage is unavailable".to_owned()),
        };
        match result {
            Ok(()) => {
                self.status = "Snippet deleted".to_owned();
                self.refresh_snippet_mode();
                self.rebuild_feature_providers();
            }
            Err(error) => self.status = error,
        }
    }

    pub(crate) fn snippet_action(&mut self, id: &str, insert: bool, _tx: &mut Tx) {
        let snippet = self.local.snippets.as_ref().and_then(|service| {
            SnippetId::parse(id)
                .ok()
                .and_then(|id| service.library().get(&id).cloned())
        });
        let Some(snippet) = snippet else {
            self.status = "Snippet was not found".to_owned();
            return;
        };
        let context = PlaceholderContext::new(unix_now());
        let text = match expand_placeholders(snippet.body(), &context) {
            Ok(text) => text,
            Err(error) => {
                self.status = format!("Snippet failed: {error}");
                return;
            }
        };
        if insert {
            self.expect_clipboard_replay(&ClipboardContent::Text(text.clone()));
            let target = self.local.insertion_target.clone();
            match run_insertion_paste(text.clone(), target, true, self.native_hwnd()) {
                Ok(outcome) => {
                    self.status = format_insertion_outcome(&outcome, snippet.name());
                    if matches!(outcome, InsertionOutcome::Inserted { .. }) {
                        self.dismiss(true);
                    }
                }
                Err(error) => {
                    self.status = format!("Snippet copy failed: {error}");
                }
            }
        } else {
            match self.write_clipboard(&ClipboardContent::Text(text.clone())) {
                Ok(()) => {
                    self.status = format!("Copied snippet {:?}", snippet.name());
                    self.dismiss(true);
                }
                Err(error) => self.status = format!("Snippet copy failed: {error}"),
            }
        }
    }

    pub(crate) fn activate_scripts(&mut self, _tx: &mut Tx) {
        let query = self.feature_edit.text.trim().to_owned();
        if let Some(payload) = query.strip_prefix("new ") {
            self.create_script_quick(payload);
            return;
        }
        if let Some(name) = query.strip_prefix("delete ") {
            self.delete_script_by_name(name.trim());
            return;
        }
        let intent = match self.local.mode.as_mut() {
            Some(FeatureMode::Scripts(mode)) if mode.rows().is_empty() && query.is_empty() => {
                self.form_begin_new(false);
                return;
            }
            Some(FeatureMode::Scripts(mode)) => mode.activate(),
            _ => None,
        };
        match intent {
            Some(ScriptIntent::Run { id }) | Some(ScriptIntent::Retry { id }) => {
                self.run_script(&id)
            }
            Some(ScriptIntent::Cancel { run }) => self.cancel_script(run),
            Some(ScriptIntent::Create) => self.form_begin_new(false),
            Some(ScriptIntent::Edit { id }) => {
                if let Some(FeatureMode::Scripts(mode)) = self.local.mode.as_mut()
                    && let Some(index) = mode.visible_indices().iter().position(|visible| {
                        mode.rows().get(*visible).is_some_and(|row| row.id == id)
                    })
                {
                    mode.select_index(index);
                    self.form_begin_edit(false, false);
                }
            }
            Some(ScriptIntent::Delete { id }) => {
                let driver = self.driver.as_ref();
                let result = match (self.local.scripts.as_mut(), driver) {
                    (Some(service), Some(driver)) => {
                        ScriptId::new(id).map_err(|e| e.to_string()).and_then(|id| {
                            service
                                .delete(driver, &id)
                                .map(|_| ())
                                .map_err(|e| e.to_string())
                        })
                    }
                    _ => Err("Script storage is unavailable".to_owned()),
                };
                match result {
                    Ok(()) => {
                        self.status = "Script deleted".to_owned();
                        self.refresh_script_mode();
                        self.rebuild_feature_providers();
                    }
                    Err(error) => self.status = error,
                }
            }
            None => {
                if !self.script_running() {
                    self.status = "Select a script first".to_owned();
                }
            }
        }
    }

    fn create_script_quick(&mut self, payload: &str) {
        let Some((name, program)) = payload.split_once(':') else {
            self.status = "Type: new <name>: <program> [args]".to_owned();
            return;
        };
        let mut parts = program.split_whitespace();
        let Some(program) = parts.next() else {
            self.status = "Enter a program after the colon".to_owned();
            return;
        };
        let args = parts.map(str::to_owned).collect::<Vec<_>>();
        let driver = self.driver.as_ref();
        let result = match (self.local.scripts.as_mut(), driver) {
            (Some(service), Some(driver)) => service
                .create_with(
                    driver,
                    name.trim(),
                    None,
                    program,
                    args,
                    None,
                    "",
                    unix_now(),
                )
                .map(|_| ())
                .map_err(|e| e.to_string()),
            _ => Err("Script storage is unavailable".to_owned()),
        };
        match result {
            Ok(()) => {
                self.status = format!("Created script {name:?}");
                self.refresh_script_mode();
                self.rebuild_feature_providers();
                self.feature_edit = TextEdit::new("");
            }
            Err(error) => self.status = error,
        }
    }

    fn delete_script_by_name(&mut self, name: &str) {
        let id = self.local.scripts.as_ref().and_then(|service| {
            service
                .library()
                .iter()
                .find(|script| script.name.eq_ignore_ascii_case(name))
                .map(|script| script.id.as_str().to_owned())
        });
        let Some(id) = id else {
            self.status = format!("No script named {name:?}");
            return;
        };
        let driver = self.driver.as_ref();
        let result = match (self.local.scripts.as_mut(), driver) {
            (Some(service), Some(driver)) => {
                ScriptId::new(id).map_err(|e| e.to_string()).and_then(|id| {
                    service
                        .delete(driver, &id)
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                })
            }
            _ => Err("Script storage is unavailable".to_owned()),
        };
        match result {
            Ok(()) => {
                self.status = "Script deleted".to_owned();
                self.refresh_script_mode();
                self.rebuild_feature_providers();
            }
            Err(error) => self.status = error,
        }
    }

    pub(crate) fn script_running(&self) -> bool {
        self.local.active_run.is_some()
    }

    fn run_script(&mut self, id: &str) {
        if self.local.active_run.is_some() {
            self.status = "A script is already running".to_owned();
            return;
        }
        let Some(script) = self.local.scripts.as_ref().and_then(|service| {
            ScriptId::new(id)
                .ok()
                .and_then(|id| service.library().get(&id).cloned())
        }) else {
            self.status = "Script was not found".to_owned();
            return;
        };
        match self.local.runner.start(&script) {
            Ok(run) => {
                self.local.active_run = Some((run, script.id.as_str().to_owned()));
                self.local.active_script_id = Some(script.id.as_str().to_owned());
                if let Some(FeatureMode::Scripts(mode)) = self.local.mode.as_mut() {
                    mode.begin_run(script.id.as_str(), run.get());
                    mode.clear_console();
                    mode.push_console(
                        ConsoleStream::Info,
                        format!("$ {} {}", script.program, quote_arguments(&script.args)),
                    );
                }
                self.status = format!("Running {}", script.name);
                self.last_script_poll = Instant::now();
                self.refresh_home();
            }
            Err(error) => {
                self.status = format!("Could not start script: {error}");
                if let Some(FeatureMode::Scripts(mode)) = self.local.mode.as_mut() {
                    mode.handle_event(ScriptConsoleEvent::Error(error.to_string()));
                }
            }
        }
    }

    fn cancel_script(&mut self, run: u64) {
        let run_id = RunId::from(run);
        match self.local.runner.cancel(run_id) {
            Ok(_) => {
                if let Some(FeatureMode::Scripts(mode)) = self.local.mode.as_mut() {
                    mode.handle_event(ScriptConsoleEvent::Killed);
                }
                self.local.active_run = None;
                self.local.active_script_id = None;
                self.status = "Script cancelled".to_owned();
                self.refresh_home();
            }
            Err(error) => self.status = format!("Cancel failed: {error}"),
        }
    }

    pub(crate) fn poll_scripts(&mut self) -> bool {
        if self.local.active_run.is_none() {
            return false;
        }
        if self.last_script_poll.elapsed() < Duration::from_millis(40) {
            return false;
        }
        self.last_script_poll = Instant::now();
        let mut changed = false;
        let mut terminal = false;
        while let Some(event) = self.local.runner.try_recv() {
            changed = true;
            let converted = match &event {
                ScriptEvent::Started => None,
                ScriptEvent::Stdout(line) => Some(ScriptConsoleEvent::Stdout(line.clone())),
                ScriptEvent::Stderr(line) => Some(ScriptConsoleEvent::Stderr(line.clone())),
                ScriptEvent::Exited { code } => Some(ScriptConsoleEvent::Exited { code: *code }),
                ScriptEvent::Killed => Some(ScriptConsoleEvent::Killed),
                ScriptEvent::Error(reason) => Some(ScriptConsoleEvent::Error(reason.clone())),
                ScriptEvent::Truncated { dropped } => {
                    Some(ScriptConsoleEvent::Truncated { dropped: *dropped })
                }
            };
            if event.is_terminal() {
                terminal = true;
            }
            if let Some(converted) = converted
                && let Some(FeatureMode::Scripts(mode)) = self.local.mode.as_mut()
            {
                mode.handle_event(converted);
                self.status = mode.status().to_owned();
            }
        }
        if terminal {
            self.local.active_run = None;
            self.local.active_script_id = None;
            self.refresh_home();
        }
        changed
    }

    pub(crate) fn refresh_windows(&mut self) {
        if matches!(&self.local.mode, Some(FeatureMode::Windows(mode)) if mode.catalog) {
            self.update_window_catalog();
            return;
        }
        if let Some(fixture) = &self.local.windows_fixture {
            #[cfg(windows)]
            if let Some(FeatureMode::Windows(mode)) = self.local.mode.as_mut() {
                mode.replace_fixture(fixture.clone());
            }
            #[cfg(not(windows))]
            let _ = fixture;
            return;
        }
        match list_windows() {
            Ok(windows) => {
                self.local.windows = windows;
                #[cfg(windows)]
                if let Some(FeatureMode::Windows(existing)) = self.local.mode.as_mut() {
                    let query = existing.query().to_owned();
                    existing.replace_snapshot(WindowMode::checked_snapshot(None));
                    existing.apply_query(&query);
                }
                #[cfg(not(windows))]
                if let Some(FeatureMode::Windows(existing)) = self.local.mode.as_mut() {
                    let query = existing.query().to_owned();
                    let mut mode = WindowMode::open(false);
                    mode.refresh();
                    *existing = mode;
                    existing.apply_query(&query);
                }
                self.rebuild_feature_providers();
            }
            Err(error) => {
                self.status = format!("Window list unavailable: {error}");
            }
        }
    }

    pub(crate) fn activate_window_row(&mut self, tx: &mut Tx) {
        let (row, target) = match self.local.mode.as_ref() {
            Some(FeatureMode::Windows(mode)) => {
                let Some(row) = mode.selected().cloned() else {
                    self.status = "Select a window first".to_owned();
                    return;
                };
                #[cfg(windows)]
                let target = mode.targets.get(&row.id).cloned();
                #[cfg(not(windows))]
                let target = None;
                (row, target)
            }
            _ => return,
        };
        if let Some(command_id) = row.command_id.clone() {
            #[cfg(target_os = "linux")]
            {
                use ansa_platform_api::window::management::{
                    Operation, X11WorkspaceSelection, apply_x11_with_preferences,
                    switch_x11_workspace,
                };
                if let Some(index) = command_id
                    .strip_prefix("move-workspace:")
                    .and_then(|value| value.parse::<u32>().ok())
                {
                    let target = self.local.x11_workspace_target.take();
                    let Some(target) = target else {
                        self.status = "Select a window before moving it to a workspace.".to_owned();
                        return;
                    };
                    self.hide_for_x11();
                    let preferences = self.window.settings.placement_preferences();
                    let result = apply_x11_with_preferences(
                        &target,
                        Operation::Workspace(index),
                        preferences,
                    );
                    self.status = match result {
                        Ok(outcome) => format!("Move to workspace: {outcome}"),
                        Err(error) => format!("Move to workspace failed: {error}"),
                    };
                    self.sync_window_height(tx);
                    return;
                }
                if let Some(index) = command_id
                    .strip_prefix("switch-workspace:")
                    .and_then(|value| value.parse::<u32>().ok())
                {
                    self.hide_for_x11();
                    let result = switch_x11_workspace(X11WorkspaceSelection::Index(index));
                    self.status = match result {
                        Ok(outcome) => format!("Switch workspace: {outcome}"),
                        Err(error) => format!("Switch workspace failed: {error}"),
                    };
                    self.sync_window_height(tx);
                    return;
                }
            }
            if matches!(
                command_id.as_str(),
                "presets" | "layouts" | "choose-display"
            ) {
                let target_query = if command_id == "presets" {
                    "window management"
                } else {
                    "window management saved layouts"
                };
                if command_id != "choose-display" {
                    self.local.notice = None;
                    self.feature_edit = TextEdit::new(String::new());
                    let _ = target_query;
                }
                self.execute_window_command(&command_id, tx);
                return;
            }
            self.execute_window_command(&command_id, tx);
            return;
        }
        if let Some(operation) = row.operation {
            #[cfg(windows)]
            let target = target.or_else(|| self.local.window_target.clone());
            self.run_management_operation(target, operation);
            return;
        }
        let action = if let Some(mode) = match self.local.mode.as_ref() {
            Some(FeatureMode::Windows(mode)) => Some(mode),
            _ => None,
        } {
            if mode.query().contains('|') {
                let tail = mode.query().rsplit('|').next().unwrap_or("focus").trim();
                WindowAction::parse(tail).unwrap_or(WindowAction::Focus)
            } else {
                WindowAction::Focus
            }
        } else {
            WindowAction::Focus
        };
        match perform_window_action(row.id, action) {
            Ok(outcome) => {
                self.status = format!("{} on {}: {outcome}", action.label(), row.title);
                self.dismiss(true);
            }
            Err(error) => {
                self.status = format!("{} on {} failed: {error}", action.label(), row.title);
            }
        }
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn unix_window_action_entries(&self) -> Vec<(&'static str, &'static str)> {
        let mut entries = Vec::new();
        let has = |id: &str| self.local.unix_window_commands.contains(&id);
        if has("move-to-workspace") {
            entries.push(("move-to-workspace", "Move Window to Workspace"));
        }
        if has("switch-workspace") {
            entries.push(("switch-workspace", "Switch to Workspace"));
        }
        if has("switch-next-workspace") {
            entries.push(("switch-next-workspace", "Next Workspace"));
        }
        if has("switch-previous-workspace") {
            entries.push(("switch-previous-workspace", "Previous Workspace"));
        }
        if has("left-half") {
            entries.push(("settings", "Window Management Settings"));
        }
        for definition in ansa_platform_api::window::management::UNIX_COMMANDS {
            if has(definition.id) {
                entries.push((definition.id, definition.title));
            }
        }
        entries
    }

    #[cfg(target_os = "linux")]
    fn hide_for_x11(&mut self) {
        self.leave_feature_mode();
        self.feature_edit = TextEdit::new("");
        self.query = TextEdit::new("");
        self.query.focused = true;
        self.engine.set_query("");
        self.emoji_query = None;
        self.panel = None;
        self.detail = None;
        self.sync_window_height_requested();
        self.dismiss(false);
    }

    #[cfg(target_os = "linux")]
    fn open_x11_workspace_picker(&mut self, moving: bool, tx: &mut Tx) {
        let workspaces = match ansa_platform_api::window::management::x11_workspaces() {
            Ok(workspaces) => workspaces,
            Err(error) => {
                self.status = error.to_string();
                self.local.notice = Some(self.status.clone());
                return;
            }
        };
        self.panel = None;
        self.detail = None;
        self.setup = None;
        self.local.mode = Some(FeatureMode::Windows(WindowMode::workspace_picker(
            &workspaces,
            moving,
        )));
        self.feature_edit = TextEdit::new("");
        self.feature_edit.focused = true;
        self.query = TextEdit::new("");
        self.query.focused = false;
        self.engine.set_query("");
        self.emoji_query = None;
        tx.focus("feature-search", false);
        self.sync_window_height(tx);
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) fn execute_unix_window_command(
        &mut self,
        id: &str,
        window_target: Option<(u64, u32)>,
        tx: &mut Tx,
    ) {
        if id == "manage" {
            self.enter_feature(FeatureKind::Windows, "", tx);
            return;
        }
        #[cfg(target_os = "linux")]
        {
            use ansa_platform_api::window::WindowOutcome;
            use ansa_platform_api::window::management::{
                Operation, X11WorkspaceSelection, apply_x11_placement, apply_x11_with_preferences,
                capture_x11_window, switch_x11_workspace,
            };
            let row_target =
                window_target.and_then(|(id, pid)| capture_x11_window(id, pid).ok().flatten());
            if self.local.unix_window_commands.contains(&id) {
                match id {
                    "switch-workspace" => {
                        self.open_x11_workspace_picker(false, tx);
                        return;
                    }
                    "move-to-workspace" => {
                        let target = row_target.or_else(|| self.local.x11_placement_target.clone());
                        let Some(target) = target else {
                            self.status =
                                "Focus a window and summon ansa before moving it to a workspace."
                                    .to_owned();
                            self.local.notice = Some(self.status.clone());
                            return;
                        };
                        self.local.x11_workspace_target = Some(target);
                        self.open_x11_workspace_picker(true, tx);
                        return;
                    }
                    "switch-next-workspace" | "switch-previous-workspace" => {
                        let step = if id == "switch-next-workspace" { 1 } else { -1 };
                        self.hide_for_x11();
                        let result = switch_x11_workspace(X11WorkspaceSelection::Step(step));
                        self.status = match result {
                            Ok(outcome) => format!("Workspace switch: {outcome}"),
                            Err(error) => format!("Workspace switch failed: {error}"),
                        };
                        self.sync_window_height(tx);
                        return;
                    }
                    _ => {}
                }
            }
            if id == "settings" {
                self.open_window_editor(crate::window_editor::EditorKind::Settings, tx);
                return;
            }
            if self.local.unix_window_commands.contains(&id)
                && let Some(operation) = self.window.settings.operation(id)
            {
                let target = row_target.or_else(|| self.local.x11_placement_target.clone());
                let Some(target) = target else {
                    self.status = "Focus an application and use the global ansa shortcut to capture a target.".to_owned();
                    self.local.notice = Some(self.status.clone());
                    return;
                };
                let restore = !matches!(
                    operation,
                    Operation::Minimize
                        | Operation::Close
                        | Operation::Focus
                        | Operation::Workspace(_)
                        | Operation::WorkspaceStep(_)
                );
                self.hide_for_x11();
                if restore {
                    let _ = apply_x11_placement(&target, Operation::Focus);
                }
                let preferences = self.window.settings.placement_preferences();
                let result = apply_x11_with_preferences(&target, operation, preferences);
                let applied = matches!(&result, Ok(WindowOutcome::Applied));
                self.status = match &result {
                    Ok(outcome) => format!("{}: {outcome}", id),
                    Err(error) => format!("{id}: {error}"),
                };
                if applied && let Ok(command_id) = CommandId::from_parts("window", id) {
                    self.record_use(&command_id);
                }
                self.sync_window_height(tx);
                return;
            }
            self.status = "This window command is not available in this session.".to_owned();
            self.local.notice = Some(self.status.clone());
        }
        #[cfg(target_os = "macos")]
        {
            let _ = (id, window_target, tx);
            self.status = "Window command is not available.".to_owned();
        }
    }

    pub(crate) fn execute_root_command(&mut self, command: &Command, tx: &mut Tx) {
        if command.id.namespace() == ansa_extensions::EXTENSION_NAMESPACE {
            let id = command.id.local().to_owned();
            self.open_extension_command(&id, tx);
            self.record_use(&command.id);
            self.sync_window_height(tx);
            return;
        }
        let command_id = command.id.as_str();
        if command_id == crate::ai::AI_ASK_COMMAND_ID {
            self.open_quick_ai("", tx);
            self.record_use(&command.id);
            return;
        }
        if command_id == crate::ai::AI_CHAT_COMMAND_ID {
            self.open_ai_chat(tx);
            self.record_use(&command.id);
            return;
        }
        if let Some(rest) = command_id.strip_prefix("ansa:ai-use:") {
            let rest = rest.to_owned();
            self.ai_execute_fallback(&rest, tx);
            self.record_use(&command.id);
            return;
        }
        if let Some(action_id) = command_id.strip_prefix(crate::ai::QUICK_ACTION_PREFIX) {
            let action_id = action_id.to_owned();
            self.ai_trigger_quick_action(&action_id, tx);
            self.record_use(&command.id);
            return;
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        if command.id.namespace() == "window" {
            let id = command.id.local().to_owned();
            self.query = TextEdit::new("");
            self.query.focused = true;
            self.feature_edit = TextEdit::new("");
            self.engine.set_query("");
            self.execute_unix_window_command(&id, None, tx);
            self.record_use(&command.id);
            self.sync_window_height(tx);
            return;
        }

        match &command.kind {
            CommandKind::Application { path } => {
                #[cfg(not(windows))]
                let _ = path;
                let title = command.title.clone();
                let id = command.id.clone();
                if self.demo {
                    self.status = format!("Demo mode: simulated launch of {title}");
                    self.record_use(&id);
                    self.dismiss(true);
                    return;
                }
                #[cfg(not(windows))]
                let entry = self
                    .native_entries
                    .iter()
                    .find(|entry| entry.id == command.id.as_str())
                    .cloned();
                #[cfg(windows)]
                let outcome =
                    ansa_platform_api::launch_or_switch_identified(path, command.id.as_str());
                #[cfg(not(windows))]
                let outcome = match entry {
                    Some(entry) => ansa_platform_api::launch_or_switch_selected(&entry),
                    None => LaunchOutcome::NoTarget {
                        reason: "The selected application is not in the current catalog.".into(),
                    },
                };
                self.status = format!("{title}: {}", launch_outcome_label(&outcome));
                if matches!(
                    outcome,
                    LaunchOutcome::Launched
                        | LaunchOutcome::Switched { .. }
                        | LaunchOutcome::SwitchedApplication { .. }
                ) {
                    self.record_use(&id);
                    self.dismiss(true);
                }
            }
            CommandKind::Quicklink { url } => {
                let title = command.title.clone();
                let id = command.id.clone();
                match ansa_platform_api::open_url(url) {
                    Ok(()) => {
                        self.record_use(&id);
                        self.status = format!("Opened {title}");
                        self.dismiss(true);
                    }
                    Err(error) => self.status = format!("{title}: {error}"),
                }
            }
            CommandKind::Builtin(builtin) => {
                use ansa_domain::BuiltinCommand::*;
                match builtin {
                    Settings => self.show_settings(tx),
                    RefreshApplications => {
                        self.refresh_catalog_sync();
                        self.status = "Application catalog refreshed".to_owned();
                    }
                    About => {
                        self.detail = Some(crate::about_text());
                    }
                    Confetti => self.fire_confetti(),
                }
            }
            CommandKind::Feature { namespace } => {
                if command.id.as_str() == crate::daily::SETUP_COMMAND_ID {
                    if let Some(driver) = self.driver.as_ref() {
                        self.setup = Some(SetupState::new(driver.onboarding()));
                    }
                    return;
                }
                if command.id.as_str() == crate::daily::CAMERA_COMMAND_ID {
                    self.open_camera(tx);
                    self.record_use(&command.id);
                    return;
                }
                if command.id.as_str() == ansa_alpha::CLIPBOARD_MANAGE_COMMAND_ID {
                    self.enter_feature(FeatureKind::Clipboard, "", tx);
                } else if command.id.as_str() == ansa_alpha::SNIPPET_MANAGE_COMMAND_ID {
                    self.enter_feature(FeatureKind::Snippets, "", tx);
                } else if command.id.as_str() == ansa_alpha::SCRIPT_MANAGE_COMMAND_ID {
                    self.enter_feature(FeatureKind::Scripts, "", tx);
                } else if command.id.as_str() == ansa_alpha::WINDOW_CATALOG_COMMAND_ID {
                    self.enter_feature(FeatureKind::Windows, "", tx);
                } else if namespace == "snippet" {
                    let id = command.id.local().to_owned();
                    self.snippet_action(&id, true, tx);
                } else if namespace == "script" {
                    self.run_script(command.id.local());
                } else if namespace == "window" {
                    let id = command.id.local().to_owned();
                    self.execute_window_command(&id, tx);
                    self.record_use(&command.id);
                } else if namespace == "clipboard"
                    && let Ok(id) = command.id.local().parse::<u64>()
                {
                    self.clipboard_paste_action(id, false, tx);
                }
            }
        }
    }
}

fn data_first_focus(snippet: bool, duplicate: bool) -> usize {
    if duplicate {
        return 0;
    }
    if snippet { 3 } else { 2 }
}

fn launch_outcome_label(outcome: &LaunchOutcome) -> String {
    match outcome {
        LaunchOutcome::Launched => "launched".to_owned(),
        LaunchOutcome::Switched { window } => format!("switched (0x{window:x})"),
        LaunchOutcome::SwitchedApplication { process_id } => {
            format!("switched (pid {process_id})")
        }
        LaunchOutcome::Denied { reason } | LaunchOutcome::Failed { reason } => reason.clone(),
        LaunchOutcome::Unverified { reason } | LaunchOutcome::NoTarget { reason } => reason.clone(),
    }
}

fn format_insertion_outcome(outcome: &InsertionOutcome, subject: &str) -> String {
    match outcome {
        InsertionOutcome::Copied { .. } => format!("{subject} copied"),
        InsertionOutcome::Inserted { .. } => format!("{subject} inserted"),
        InsertionOutcome::CopyFallback { reason, .. } => {
            format!("{subject} copied ({}): {reason}", "insertion unavailable")
        }
        InsertionOutcome::Denied { reason, copied } => {
            if *copied {
                format!("{subject} copied; insertion denied: {reason}")
            } else {
                format!("{subject} not copied; insertion denied: {reason}")
            }
        }
        InsertionOutcome::Unverified { reason, .. } => {
            format!("{subject} copied; paste sent to target (not verified: {reason})")
        }
        InsertionOutcome::ClipboardConflict => {
            format!("{subject}: another application replaced the clipboard before paste")
        }
    }
}

impl Launcher {
    /// Writes clipboard content through the platform-native path and remembers
    /// it as an Ansa-owned replay so polling never re-captures our own write.
    pub(crate) fn write_clipboard(&mut self, content: &ClipboardContent) -> Result<(), String> {
        self.expect_clipboard_replay(content);
        #[cfg(windows)]
        {
            let owner = self
                .native_hwnd()
                .and_then(std::num::NonZeroIsize::new)
                .ok_or_else(|| "launcher window is unavailable".to_owned())?;
            match content {
                ClipboardContent::Text(text) => ansa_clipboard::write_clipboard_text(owner, text),
                ClipboardContent::Image {
                    bytes, encoding, ..
                } => ansa_clipboard::write_clipboard_image(owner, bytes, *encoding),
                ClipboardContent::FileList(paths) => {
                    ansa_clipboard::write_clipboard_files(owner, paths)
                }
            }
            .map_err(|error| error.to_string())
        }
        #[cfg(not(windows))]
        {
            let _ = self;
            ansa_clipboard::write_clipboard_content(content).map_err(|error| error.to_string())
        }
    }

    pub(crate) fn copy_text(&mut self, text: &str) -> Result<(), String> {
        self.write_clipboard(&ClipboardContent::Text(text.to_owned()))
    }

    pub(crate) fn window_action_on(&mut self, id: u64, action: WindowAction) {
        match perform_window_action(id, action) {
            Ok(outcome) => {
                self.status = format!("{}: {outcome}", action.label());
                self.dismiss(true);
            }
            Err(error) => self.status = format!("{} failed: {error}", action.label()),
        }
    }

    pub(crate) fn toggle_clipboard_pause(&mut self) {
        let status = self.local.clipboard.as_ref().map(|service| service.state());
        let Some(state) = status else {
            return;
        };
        let next = !state.paused;
        if let Some(service) = self.local.clipboard.as_mut() {
            service.set_paused(next);
        }
        self.persist_clipboard_flag(SettingKey::ClipboardPaused, next);
        self.status = if next {
            "Clipboard capture paused".to_owned()
        } else {
            "Clipboard capture resumed".to_owned()
        };
        let query = self.feature_edit.text.clone();
        self.refresh_clipboard_rows(&query);
    }
}

pub(crate) fn run_insertion_paste(
    text: String,
    target: Option<InsertionTarget>,
    automatic: bool,
    clipboard_window: Option<isize>,
) -> Result<InsertionOutcome, String> {
    #[cfg(windows)]
    let mut host: Box<dyn ansa_clipboard::InsertionHost> = match clipboard_window {
        Some(hwnd) => {
            Box::new(ansa_platform_windows::WindowsInsertionHost::new().with_clipboard_window(hwnd))
        }
        None => ansa_platform_api::insertion::system_insertion_host(),
    };
    #[cfg(not(windows))]
    let mut host = ansa_platform_api::insertion::system_insertion_host();
    #[cfg(not(windows))]
    let _ = clipboard_window;
    if automatic && let Some(target) = target {
        let config = InsertionConfig {
            automatic_enabled: true,
            allow_focus_request: true,
            allow_input_injection: true,
        };
        let mut paste = TransactionPaste::new(host.as_mut(), &target);
        let outcome = ansa_clipboard::PasteTarget::paste_text(
            &mut paste,
            &text,
            InsertionPolicy::Automatic,
            config,
        );
        return Ok(outcome);
    }
    let content = ClipboardContent::Text(text);
    ansa_clipboard::InsertionHost::write_clipboard(host.as_mut(), &content)
        .map(|sequence| InsertionOutcome::Copied { sequence })
        .map_err(|error| error.to_string())
}

pub(crate) fn load_native_icon(
    source: &str,
    data_dir: &std::path::Path,
) -> Option<Arc<rune::Pixels>> {
    #[cfg(not(windows))]
    let _ = data_dir;
    #[cfg(windows)]
    let path = {
        let entry = ansa_platform_api::extract_icon_to_ico(source, &data_dir.join("icons")).ok()?;
        std::path::PathBuf::from(entry.path)
    };
    #[cfg(not(windows))]
    let path = ansa_platform_api::resolve_application_icon(source).ok()?;
    let rgba = if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("icns"))
    {
        load_icns_rgba(&path)?
    } else {
        image::open(&path).ok()?.to_rgba8()
    };
    let (width, height) = rgba.dimensions();
    Some(Arc::new(rune::Pixels::from_rgba(
        width,
        height,
        rgba.into_raw(),
    )))
}

fn load_icns_rgba(path: &std::path::Path) -> Option<image::RgbaImage> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 8 || &bytes[..4] != b"icns" {
        return None;
    }
    let mut offset = 8usize;
    let mut best: Option<image::RgbaImage> = None;
    let mut best_area = 0u64;
    while offset + 8 <= bytes.len() {
        let chunk_len = u32::from_be_bytes(bytes[offset + 4..offset + 8].try_into().ok()?) as usize;
        if chunk_len < 8 || offset + chunk_len > bytes.len() {
            break;
        }
        let data = &bytes[offset + 8..offset + chunk_len];
        if data.starts_with(b"\x89PNG\r\n\x1a\n")
            && let Ok(image) = image::load_from_memory(data)
        {
            let rgba = image.to_rgba8();
            let area = u64::from(rgba.width()) * u64::from(rgba.height());
            if area > best_area {
                best_area = area;
                best = Some(rgba);
            }
        }
        offset += chunk_len;
    }
    best
}

pub(crate) fn decode_preview_image(
    image: &crate::link_preview::PreviewImage,
) -> Option<Arc<rune::Pixels>> {
    let decoded = image::load_from_memory(&image.png).ok()?;
    let rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(Arc::new(rune::Pixels::from_rgba(
        width,
        height,
        rgba.into_raw(),
    )))
}

fn setting_snapshot_value(
    driver: &ansa_alpha::DailyDriver,
    key: SettingKey,
) -> Option<SettingValue> {
    driver
        .get_or_default(key)
        .ok()
        .map(|snapshot| snapshot.value)
}

fn clipboard_flag(driver: &ansa_alpha::DailyDriver, key: SettingKey) -> bool {
    matches!(
        setting_snapshot_value(driver, key),
        Some(SettingValue::Bool(true))
    )
}

pub(crate) fn load_clipboard_settings(driver: &ansa_alpha::DailyDriver) -> ClipboardUiSettings {
    let mut settings = ClipboardUiSettings::default();
    if let Some(SettingValue::Bool(enabled)) =
        setting_snapshot_value(driver, SettingKey::ClipboardEnabled)
    {
        settings.enabled = enabled;
    }
    if let Some(SettingValue::Hotkey(shortcut)) =
        setting_snapshot_value(driver, SettingKey::ClipboardHistoryShortcut)
    {
        settings.history_shortcut = shortcut;
    }
    if let Some(SettingValue::Hotkey(shortcut)) =
        setting_snapshot_value(driver, SettingKey::ClipboardSequentialShortcut)
    {
        settings.sequential_shortcut = shortcut;
    }
    if let Some(SettingValue::ClipboardActivation(action)) =
        setting_snapshot_value(driver, SettingKey::ClipboardDefaultAction)
    {
        settings.default_action = action;
    }
    if let Some(SettingValue::ClipboardRetention(retention)) =
        setting_snapshot_value(driver, SettingKey::ClipboardRetention)
    {
        settings.retention = retention;
    }
    if let Some(SettingValue::ClipboardExcludedApps(apps)) =
        setting_snapshot_value(driver, SettingKey::ClipboardExcludedApps)
    {
        settings.excluded_apps = apps;
    }
    if let Some(SettingValue::Bool(enabled)) =
        setting_snapshot_value(driver, SettingKey::ClipboardOcrEnabled)
    {
        settings.ocr_enabled = enabled;
    }
    settings
}
