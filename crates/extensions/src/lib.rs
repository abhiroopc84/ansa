//! Declarative extension host for ansa.
//!
//! # Trust model
//!
//! Extensions are **data, not code**. User-installed extensions are JSON
//! manifests that can only open an HTTPS URL or copy text to the clipboard.
//! They cannot spawn processes, read files, make network requests, or access
//! launcher storage. The four first-party built-ins use reviewed host code:
//! Color Picker and GitHub and Spotify are pure formatting plus URL handoff,
//! and Homebrew builds argv vectors for the locally installed `brew` binary,
//! which the launcher runs through its supervised process runner without a
//! shell.
//!
//! Built-in extensions are enabled on first run. User-installed manifests are
//! loaded disabled until the user enables them from the Extensions surface,
//! where every capability is shown before consent.

#![forbid(unsafe_code)]

mod brew;
mod color;
mod github;
mod manifest;
mod named;
mod spotify;
mod templates;

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use ansa_domain::{Command, CommandId, CommandKind};
use serde::{Deserialize, Serialize};

pub use brew::{discover_brew, parse_installed, parse_outdated, parse_search};
pub use color::{Hsl, Hsv, Rgb, parse_color};
pub use github::{
    empty_notice as github_empty_notice, github_api_url, parse_github_response,
    remote_plan as github_remote_plan,
};
pub use manifest::{
    CommandSummary, ExtensionManifest, ExtensionPermission, MAX_AUTHOR_CHARS, MAX_COMMANDS,
    MAX_COPY_TEMPLATE_CHARS, MAX_DESCRIPTION_CHARS, MAX_ICON_CHARS, MAX_ID_CHARS, MAX_KEYWORDS,
    MAX_NAME_CHARS, MAX_SUBTITLE_CHARS, MAX_TITLE_CHARS, MAX_URL_TEMPLATE_CHARS, MAX_VERSION_CHARS,
    ManifestAction, ManifestCommand,
};
pub use spotify::{
    DEFAULT_SPOTIFY_REDIRECT_URI, SPOTIFY_LOGIN_SCOPES, SpotifyAuthTokens,
    credentials_available as spotify_credentials_available,
    login_client_id as spotify_login_client_id, login_configured as spotify_login_configured,
    login_redirect_uri as spotify_login_redirect_uri, parse_spotify_auth_tokens,
    parse_spotify_profile, parse_spotify_search, parse_spotify_token,
    remote_plan as spotify_remote_plan, spotify_authorize_url, spotify_search_url,
};
pub use templates::{MAX_QUERY_CHARS, percent_encode, truncate_chars};

/// Schema version for manifest files.
pub const EXTENSION_SCHEMA_VERSION: u32 = 1;
/// Schema version for the extension state file.
pub const EXTENSION_STATE_SCHEMA_VERSION: u32 = 1;
/// Maximum user-installed manifests loaded from disk.
pub const MAX_INSTALLED_EXTENSIONS: usize = 32;
/// Maximum manifest file size in bytes.
pub const MAX_MANIFEST_BYTES: u64 = 32 * 1024;
/// Search provider name used by the launcher composition root.
pub const EXTENSION_PROVIDER_NAME: &str = "extensions";
/// Provider priority: optional expansion after core catalog and features.
pub const EXTENSION_PROVIDER_PRIORITY: i32 = 40;
/// Command identity that opens the Extensions manager.
pub const EXTENSION_MANAGE_COMMAND_ID: &str = "extension:manage";
/// Feature namespace intercepted by the desktop shell.
pub const EXTENSION_NAMESPACE: &str = "extension";
/// Directory name under the ansa data directory.
pub const EXTENSIONS_DIR: &str = "extensions";
/// State file name inside the extensions directory.
pub const EXTENSION_STATE_FILE: &str = "state.json";

/// Built-in or user-installed implementation family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionKind {
    Color,
    Spotify,
    GitHub,
    Brew,
    Declarative,
}

/// Where an extension came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionSource {
    Builtin,
    User(PathBuf),
}

/// One installed extension with its effective enabled state.
#[derive(Debug, Clone)]
pub struct InstalledExtension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: Option<String>,
    pub icon: Option<String>,
    pub keywords: Vec<String>,
    pub placeholder: String,
    pub kind: ExtensionKind,
    pub source: ExtensionSource,
    pub enabled: bool,
    pub permissions: Vec<ExtensionPermission>,
    pub commands: Vec<CommandSummary>,
    manifest: Option<ExtensionManifest>,
}

impl InstalledExtension {
    pub fn is_builtin(&self) -> bool {
        matches!(self.source, ExtensionSource::Builtin)
    }

    pub fn is_user_installed(&self) -> bool {
        !self.is_builtin()
    }

    pub fn manifest_path(&self) -> Option<&Path> {
        match &self.source {
            ExtensionSource::Builtin => None,
            ExtensionSource::User(path) => Some(path),
        }
    }

    pub fn placeholder(&self) -> &str {
        &self.placeholder
    }
}

/// What a Homebrew command should do with its output when it exits cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunOutcome {
    /// Keep the streamed output in the preview console.
    ShowOutput,
    /// Parse `brew list --versions` into interactive package rows.
    Installed,
    /// Parse `brew list --cask --versions` into interactive cask rows.
    InstalledCasks,
    /// Parse `brew outdated` into rows that can be upgraded.
    Outdated,
    /// Parse `brew search` into formula and cask rows.
    Search,
}

/// GitHub API work that the desktop shell performs off the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GithubLoad {
    SearchRepositories(String),
    SearchIssues(String),
    SearchPullRequests(String),
    SearchUsers(String),
    SearchCode(String),
    MyPullRequests,
    MyIssues,
    Notifications,
    MyRepositories,
}

impl GithubLoad {
    pub fn label(&self) -> String {
        match self {
            Self::SearchRepositories(query) => format!("repositories matching “{query}”"),
            Self::SearchIssues(query) => format!("issues matching “{query}”"),
            Self::SearchPullRequests(query) => format!("pull requests matching “{query}”"),
            Self::SearchUsers(query) => format!("users matching “{query}”"),
            Self::SearchCode(query) => format!("code matching “{query}”"),
            Self::MyPullRequests => "your pull requests".to_owned(),
            Self::MyIssues => "your issues".to_owned(),
            Self::Notifications => "notifications".to_owned(),
            Self::MyRepositories => "your repositories".to_owned(),
        }
    }

    pub fn needs_token(&self) -> bool {
        matches!(
            self,
            Self::SearchCode(_)
                | Self::MyPullRequests
                | Self::MyIssues
                | Self::Notifications
                | Self::MyRepositories
        )
    }
}

/// Spotify catalog search categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotifyCategory {
    All,
    Tracks,
    Albums,
    Artists,
    Playlists,
}

impl SpotifyCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "Spotify",
            Self::Tracks => "tracks",
            Self::Albums => "albums",
            Self::Artists => "artists",
            Self::Playlists => "playlists",
        }
    }
}

/// Spotify Web API search work performed off the UI thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpotifySearch {
    All(String),
    Tracks(String),
    Albums(String),
    Artists(String),
    Playlists(String),
}

impl SpotifySearch {
    pub fn query(&self) -> &str {
        match self {
            Self::All(query)
            | Self::Tracks(query)
            | Self::Albums(query)
            | Self::Artists(query)
            | Self::Playlists(query) => query,
        }
    }

    pub fn category(&self) -> SpotifyCategory {
        match self {
            Self::All(_) => SpotifyCategory::All,
            Self::Tracks(_) => SpotifyCategory::Tracks,
            Self::Albums(_) => SpotifyCategory::Albums,
            Self::Artists(_) => SpotifyCategory::Artists,
            Self::Playlists(_) => SpotifyCategory::Playlists,
        }
    }

    pub fn label(&self) -> String {
        format!("Spotify {} for “{}”", self.category().label(), self.query())
    }
}

/// Remote catalog work that the shell resolves asynchronously.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteLoad {
    Github(GithubLoad),
    Spotify(SpotifySearch),
}

impl RemoteLoad {
    pub fn label(&self) -> String {
        match self {
            Self::Github(load) => format!("GitHub: {}", load.label()),
            Self::Spotify(search) => search.label(),
        }
    }

    /// Built-in extension that owns this request.
    pub fn extension_id(&self) -> &'static str {
        match self {
            Self::Github(_) => "github",
            Self::Spotify(_) => "spotify",
        }
    }
}

/// Playback control sent to the operating system's media integration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Previous,
    Stop,
}

impl MediaCommand {
    pub fn wire(self) -> &'static str {
        match self {
            Self::PlayPause => "play-pause",
            Self::Next => "next",
            Self::Previous => "previous",
            Self::Stop => "stop",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "Play / Pause",
            Self::Next => "Next Track",
            Self::Previous => "Previous Track",
            Self::Stop => "Stop Playback",
        }
    }
}

/// What executing a result will do. The UI maps these to typed host calls;
/// none of them goes through a shell or arbitrary command interpreter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionAction {
    /// Open an HTTPS URL through the platform URL opener.
    OpenUrl { url: String },
    /// Open an allowlisted app link (currently only `spotify:`) through the
    /// platform URI opener. Only first-party built-ins construct this.
    OpenUri { uri: String },
    /// Copy text with the launcher's clipboard writer.
    Copy { text: String },
    /// Run a first-party local command with direct argv (no shell). Only the
    /// Homebrew built-in constructs this.
    Run {
        program: PathBuf,
        args: Vec<String>,
        label: String,
        outcome: RunOutcome,
    },
    /// Fetch results from a first-party remote API off the UI thread.
    Remote { load: RemoteLoad },
    /// Add or remove a saved Color Picker favorite.
    SaveColor { hex: String, name: String },
    /// Send a playback control to the host's media integration.
    Media { command: MediaCommand },
    /// Start the first-party Spotify OAuth login in the browser.
    SpotifyLogin,
    /// Delete the stored first-party Spotify login.
    SpotifyLogout,
}

impl ExtensionAction {
    pub fn badge(&self) -> &'static str {
        match self {
            Self::OpenUrl { .. } => "open",
            Self::OpenUri { .. } => "app",
            Self::Copy { .. } => "copy",
            Self::Run { .. } => "run",
            Self::Remote { .. } => "fetch",
            Self::SaveColor { .. } => "save",
            Self::Media { .. } => "media",
            Self::SpotifyLogin => "login",
            Self::SpotifyLogout => "logout",
        }
    }

    pub fn primary_label(&self) -> &'static str {
        match self {
            Self::OpenUrl { .. } => "Open Link",
            Self::OpenUri { .. } => "Open in App",
            Self::Copy { .. } => "Copy",
            Self::Run { .. } => "Run Command",
            Self::Remote { .. } => "Fetch from API",
            Self::SaveColor { .. } => "Save Color",
            Self::Media { command } => command.label(),
            Self::SpotifyLogin => "Log in with Spotify",
            Self::SpotifyLogout => "Log out of Spotify",
        }
    }

    /// The copyable/displayable target for this action.
    pub fn target(&self) -> String {
        match self {
            Self::OpenUrl { url } => url.clone(),
            Self::OpenUri { uri } => uri.clone(),
            Self::Copy { text } => text.clone(),
            Self::Remote { load } => load.label(),
            Self::SaveColor { hex, .. } => hex.clone(),
            Self::Media { command } => command.wire().to_owned(),
            Self::SpotifyLogin => "Spotify login".to_owned(),
            Self::SpotifyLogout => "Spotify logout".to_owned(),
            Self::Run { program, args, .. } => {
                let name = program
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("program");
                let name = name
                    .strip_suffix(".exe")
                    .or_else(|| name.strip_suffix(".EXE"))
                    .unwrap_or(name);
                std::iter::once(name.to_owned())
                    .chain(args.iter().map(|argument| {
                        if argument.is_empty()
                            || argument.chars().any(|character| {
                                character.is_whitespace() || matches!(character, '"' | '\'')
                            })
                        {
                            format!("\"{}\"", argument.replace('"', "\\\""))
                        } else {
                            argument.clone()
                        }
                    }))
                    .collect::<Vec<_>>()
                    .join(" ")
            }
        }
    }
}

/// An additional action offered in the Actions popup for one result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionSecondaryAction {
    pub label: String,
    pub action: ExtensionAction,
}

impl ExtensionSecondaryAction {
    pub fn new(label: impl Into<String>, action: ExtensionAction) -> Self {
        Self {
            label: label.into(),
            action,
        }
    }
}

/// One saved Color Picker favorite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedColor {
    pub hex: String,
    pub name: String,
}

/// One result rendered by an extension surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionResult {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    /// Longer preview text (may contain newlines).
    pub detail: String,
    /// Exact target: URL, URI, copied text or command line.
    pub target: String,
    /// RGB swatch for color results.
    pub swatch: Option<[u8; 3]>,
    /// Optional section header for grouped lists (Raycast-style sections).
    pub section: Option<String>,
    pub action: ExtensionAction,
    /// Extra actions shown in the Actions popup (Ctrl+K).
    pub secondary_actions: Vec<ExtensionSecondaryAction>,
}
/// Output of running one extension query.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExtensionOutput {
    pub results: Vec<ExtensionResult>,
    /// Hint or error shown when the list is empty, and as secondary guidance
    /// when results exist.
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtensionState {
    #[serde(default = "state_schema_version")]
    schema_version: u32,
    #[serde(default)]
    enabled: BTreeMap<String, bool>,
    #[serde(default)]
    saved_colors: Vec<SavedColor>,
    /// Whether the one-time Spotify login prompt has been answered/dismissed.
    #[serde(default)]
    spotify_login_prompted: bool,
}

fn state_schema_version() -> u32 {
    EXTENSION_STATE_SCHEMA_VERSION
}

impl Default for ExtensionState {
    fn default() -> Self {
        Self {
            schema_version: EXTENSION_STATE_SCHEMA_VERSION,
            enabled: BTreeMap::new(),
            saved_colors: Vec::new(),
            spotify_login_prompted: false,
        }
    }
}

/// The in-memory extension host: built-ins, validated user manifests and the
/// persisted enabled/disabled map.
#[derive(Debug)]
pub struct ExtensionHost {
    data_dir: PathBuf,
    extensions: Vec<InstalledExtension>,
    state: ExtensionState,
    warnings: Vec<String>,
    brew_path: Option<PathBuf>,
    /// Non-secret display label for an active Spotify OAuth session, or None
    /// when logged out. Tokens live in the OS credential vault owned by the
    /// shell, never in this host state.
    spotify_session: Option<String>,
}

impl ExtensionHost {
    /// Loads built-ins, user manifests from `<data_dir>/extensions` and the
    /// persisted enabled state. Invalid manifests are reported through
    /// [`ExtensionHost::warnings`] and never prevent the launcher from starting.
    pub fn load(data_dir: impl AsRef<Path>) -> Self {
        let data_dir = data_dir.as_ref().to_path_buf();
        let extensions_dir = data_dir.join(EXTENSIONS_DIR);
        let mut warnings = Vec::new();
        let state = load_state(&extensions_dir, &mut warnings);
        let mut extensions = builtin_extensions();
        let mut triggers: BTreeMap<String, String> = BTreeMap::new();
        for extension in &extensions {
            triggers.insert(extension.id.clone(), extension.id.clone());
            for keyword in &extension.keywords {
                triggers.insert(keyword.clone(), extension.id.clone());
            }
        }
        load_user_extensions(
            &extensions_dir,
            &mut extensions,
            &mut triggers,
            &mut warnings,
        );
        for extension in &mut extensions {
            extension.enabled = state
                .enabled
                .get(&extension.id)
                .copied()
                .unwrap_or(extension.is_builtin());
        }
        Self {
            data_dir,
            extensions,
            state,
            warnings,
            brew_path: brew::discover_brew(),
            spotify_session: None,
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// All installed extensions in display order: built-ins, then user
    /// manifests ordered by file name.
    pub fn extensions(&self) -> &[InstalledExtension] {
        &self.extensions
    }

    /// Non-fatal manifest and state problems found during the last load.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    pub fn extension(&self, id: &str) -> Option<&InstalledExtension> {
        self.extensions.iter().find(|extension| extension.id == id)
    }

    /// Finds an enabled extension by its id or one of its trigger keywords.
    /// Matching is ASCII case-insensitive.
    pub fn trigger(&self, token: &str) -> Option<&InstalledExtension> {
        let token = token.to_ascii_lowercase();
        self.extensions.iter().find(|extension| {
            extension.enabled
                && (extension.id == token
                    || extension.keywords.iter().any(|keyword| keyword == &token))
        })
    }

    /// Filters the manager list. Every whitespace-separated query token must
    /// appear in the id, name, description or keywords.
    pub fn filter(&self, query: &str) -> Vec<&InstalledExtension> {
        let tokens: Vec<String> = query
            .split_whitespace()
            .map(|token| token.to_ascii_lowercase())
            .collect();
        self.extensions
            .iter()
            .filter(|extension| {
                if tokens.is_empty() {
                    return true;
                }
                let haystack = format!(
                    "{} {} {} {}",
                    extension.id,
                    extension.name,
                    extension.description,
                    extension.keywords.join(" ")
                )
                .to_ascii_lowercase();
                tokens.iter().all(|token| haystack.contains(token))
            })
            .collect()
    }

    /// Reloads built-ins, manifests and state from disk while keeping the
    /// shell-owned Spotify session label.
    pub fn reload(&mut self) {
        let session = self.spotify_session.take();
        *self = Self::load(&self.data_dir);
        self.spotify_session = session;
    }

    /// Updates the non-secret Spotify account label shown in the hub. The
    /// shell sets this after reading or clearing the vault-backed session.
    pub fn set_spotify_session(&mut self, label: Option<String>) {
        self.spotify_session = label;
    }

    /// Display label for the active Spotify login, if any.
    pub fn spotify_session(&self) -> Option<&str> {
        self.spotify_session.as_deref()
    }

    /// Whether the one-time Spotify login prompt has already been dismissed or
    /// answered on this profile.
    pub fn spotify_login_prompted(&self) -> bool {
        self.state.spotify_login_prompted
    }

    /// Persists that the one-time Spotify login prompt was shown and answered.
    pub fn mark_spotify_login_prompted(&mut self) -> Result<(), String> {
        if self.state.spotify_login_prompted {
            return Ok(());
        }
        self.state.spotify_login_prompted = true;
        if let Err(error) = self.save_state() {
            self.state.spotify_login_prompted = false;
            return Err(error);
        }
        Ok(())
    }

    /// Enables or disables an extension and persists the choice immediately.
    pub fn set_enabled(&mut self, id: &str, enabled: bool) -> Result<(), String> {
        let Some(index) = self
            .extensions
            .iter()
            .position(|extension| extension.id == id)
        else {
            return Err(format!("Extension “{id}” was not found."));
        };
        let previous = self.state.enabled.get(id).copied();
        self.state.enabled.insert(id.to_owned(), enabled);
        if let Err(error) = self.save_state() {
            match previous {
                Some(value) => {
                    self.state.enabled.insert(id.to_owned(), value);
                }
                None => {
                    self.state.enabled.remove(id);
                }
            }
            return Err(error);
        }
        self.extensions[index].enabled = enabled;
        Ok(())
    }

    /// Saved Color Picker favorites in insertion order.
    pub fn saved_colors(&self) -> &[SavedColor] {
        &self.state.saved_colors
    }

    /// Adds or removes a saved color. Returns `true` when the color is now
    /// saved. The canonical uppercase `#RRGGBB` value is used for identity.
    pub fn toggle_saved_color(&mut self, hex: &str, name: &str) -> Result<bool, String> {
        let canonical = canonical_hex(hex)
            .ok_or_else(|| "Saved colors must be #RRGGBB hex values.".to_owned())?;
        let previous = self.state.saved_colors.clone();
        let saved = if let Some(index) = self
            .state
            .saved_colors
            .iter()
            .position(|color| color.hex == canonical)
        {
            self.state.saved_colors.remove(index);
            false
        } else {
            if self.state.saved_colors.len() >= 64 {
                return Err(
                    "You can save at most 64 colors. Remove one before adding another.".to_owned(),
                );
            }
            self.state.saved_colors.push(SavedColor {
                hex: canonical,
                name: truncate_chars(name.trim(), 48),
            });
            true
        };
        if let Err(error) = self.save_state() {
            self.state.saved_colors = previous;
            return Err(error);
        }
        Ok(saved)
    }

    fn save_state(&self) -> Result<(), String> {
        let directory = self.data_dir.join(EXTENSIONS_DIR);
        fs::create_dir_all(&directory)
            .map_err(|error| format!("Could not create the extensions directory: {error}"))?;
        let payload = serde_json::to_string_pretty(&self.state)
            .map_err(|error| format!("Could not serialize extension state: {error}"))?;
        fs::write(directory.join(EXTENSION_STATE_FILE), payload)
            .map_err(|error| format!("Could not save extension state: {error}"))
    }

    /// Runs an enabled extension for `input`. The query is bounded to
    /// [`MAX_QUERY_CHARS`] characters before any extension sees it.
    pub fn query(&self, id: &str, input: &str) -> Result<ExtensionOutput, String> {
        let extension = self
            .extension(id)
            .ok_or_else(|| format!("Extension “{id}” was not found."))?;
        if !extension.enabled {
            return Err(format!(
                "{} is disabled. Enable it from Extensions first.",
                extension.name
            ));
        }
        let bounded: String = input.chars().take(MAX_QUERY_CHARS).collect();
        let query = bounded.trim();
        let output = match extension.kind {
            ExtensionKind::Color => color::query(query, &self.state.saved_colors),
            ExtensionKind::Spotify => spotify::query(query, self.spotify_session.as_deref()),
            ExtensionKind::GitHub => github::query(query),
            ExtensionKind::Brew => brew::query(query, self.brew_path.as_deref()),
            ExtensionKind::Declarative => query_declarative(extension, query),
        };
        Ok(bound_output(output))
    }

    /// Decides whether typing `query` inside an extension should schedule an
    /// automatic remote API search. Only first-party built-ins with API
    /// support participate. Spotify works with a stored login or with client
    /// credentials in the environment.
    pub fn plan_remote_search(&self, extension_id: &str, query: &str) -> Option<RemoteLoad> {
        let bounded: String = query.chars().take(MAX_QUERY_CHARS).collect();
        let query = bounded.trim();
        match extension_id {
            "github" => github::remote_plan(query).map(RemoteLoad::Github),
            "spotify" if self.spotify_session.is_some() || spotify::credentials_available() => {
                spotify::remote_plan(query).map(RemoteLoad::Spotify)
            }
            _ => None,
        }
    }

    /// Builds the root-search command snapshot: the Extensions manager plus
    /// one discovery command per enabled extension.
    pub fn commands(&self) -> Vec<Command> {
        let mut commands = Vec::new();
        let enabled = self
            .extensions
            .iter()
            .filter(|extension| extension.enabled)
            .count();
        let total = self.extensions.len();
        if let Ok(id) = CommandId::parse(EXTENSION_MANAGE_COMMAND_ID) {
            commands.push(
                Command::new(
                    id,
                    "Extensions",
                    CommandKind::Feature {
                        namespace: EXTENSION_NAMESPACE.to_owned(),
                    },
                )
                .with_subtitle(format!(
                    "{enabled} of {total} enabled · Color Picker, Spotify, GitHub, Homebrew and manifests"
                ))
                .with_keywords(["extensions", "extension", "ext", "plugins", "manifests"]),
            );
        }
        for extension in self.extensions.iter().filter(|extension| extension.enabled) {
            let Ok(id) = CommandId::from_parts(EXTENSION_NAMESPACE, &extension.id) else {
                continue;
            };
            let mut keywords: Vec<String> = extension.keywords.clone();
            keywords.extend(["extension".to_owned(), "extensions".to_owned()]);
            if !keywords.iter().any(|keyword| keyword == &extension.id) {
                keywords.push(extension.id.clone());
            }
            commands.push(
                Command::new(
                    id,
                    extension.name.clone(),
                    CommandKind::Feature {
                        namespace: EXTENSION_NAMESPACE.to_owned(),
                    },
                )
                .with_subtitle(format!("Extension · {}", extension.description))
                .with_keywords(keywords),
            );
        }
        commands
    }
}

/// Bounds and sanitizes extension output before it reaches the renderer.
fn bound_output(mut output: ExtensionOutput) -> ExtensionOutput {
    output.results.truncate(64);
    for result in &mut output.results {
        result.title = truncate_chars(&result.title, 96);
        result.subtitle = truncate_chars(&result.subtitle, 160);
        result.detail = truncate_chars(&result.detail, 1024);
        result.target = truncate_chars(&result.target, 2048);
        if result.badge.chars().count() > 8 {
            result.badge = result.badge.chars().take(8).collect();
        }
        if let Some(section) = &mut result.section {
            *section = truncate_chars(section, 48);
        }
        result.secondary_actions.truncate(8);
        for secondary in &mut result.secondary_actions {
            secondary.label = truncate_chars(&secondary.label, 48);
        }
    }
    output
}

fn canonical_hex(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_start_matches('#');
    if trimmed.len() != 6 || !trimmed.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("#{}", trimmed.to_ascii_uppercase()))
}

fn query_declarative(extension: &InstalledExtension, input: &str) -> ExtensionOutput {
    let Some(manifest) = extension.manifest.as_ref() else {
        return ExtensionOutput {
            results: Vec::new(),
            notice: Some("This extension has no manifest.".to_owned()),
        };
    };
    let results: Vec<ExtensionResult> = manifest
        .commands
        .iter()
        .filter(|command| !(command.requires_query && input.is_empty()))
        .filter(|command| manifest::command_matches(command, input))
        .filter_map(|command| manifest::expand_command(command, input))
        .collect();
    let notice = if results.is_empty() {
        Some(if input.is_empty() {
            format!("{} has no runnable commands.", extension.name)
        } else {
            format!(
                "No commands in {} match “{}”.",
                extension.name,
                truncate_chars(input, 48)
            )
        })
    } else {
        None
    };
    ExtensionOutput { results, notice }
}

#[allow(clippy::too_many_arguments)]
fn builtin_extension(
    id: &str,
    name: &str,
    description: &str,
    icon: &str,
    keywords: &[&str],
    placeholder: &str,
    kind: ExtensionKind,
    permissions: &[ExtensionPermission],
    commands: &[(&str, &str)],
) -> InstalledExtension {
    InstalledExtension {
        id: id.to_owned(),
        name: name.to_owned(),
        version: "2.0.0".to_owned(),
        description: description.to_owned(),
        author: Some("ansa".to_owned()),
        icon: Some(icon.to_owned()),
        keywords: keywords
            .iter()
            .map(|keyword| (*keyword).to_owned())
            .collect(),
        placeholder: placeholder.to_owned(),
        kind,
        source: ExtensionSource::Builtin,
        enabled: true,
        permissions: permissions.to_vec(),
        commands: commands
            .iter()
            .map(|(title, subtitle)| CommandSummary {
                title: (*title).to_owned(),
                subtitle: (*subtitle).to_owned(),
            })
            .collect(),
        manifest: None,
    }
}

fn builtin_extensions() -> Vec<InstalledExtension> {
    vec![
        builtin_extension(
            "color",
            "Color Picker",
            "Convert, name and save colors: HEX, RGB, HSL, HSV, HWB, CMYK and OKLCH.",
            "palette",
            &["color", "colour", "colors", "colours", "hex", "palette"],
            "Enter a color like #ff6600, rgb(255, 102, 0) or tomato",
            ExtensionKind::Color,
            &[ExtensionPermission::Clipboard],
            &[
                (
                    "Convert colors",
                    "HEX, RGB, HSL, HSV, HWB, CMYK, OKLCH and CSS names",
                ),
                ("Name colors", "Closest CSS color name for any color"),
                ("Variations", "Tints, shades and complementary colors"),
                (
                    "Saved colors",
                    "Favorite colors appear when the query is empty; Ctrl K saves colors",
                ),
            ],
        ),
        builtin_extension(
            "spotify",
            "Spotify",
            "Control playback, search your catalog and open Spotify links.",
            "play",
            &["spotify"],
            "Search Spotify (tracks, albums, artists, playlists) or paste a link",
            ExtensionKind::Spotify,
            &[
                ExtensionPermission::OpenLinks,
                ExtensionPermission::OpenAppLinks,
                ExtensionPermission::Network,
                ExtensionPermission::MediaControls,
            ],
            &[
                (
                    "Playback controls",
                    "Play/Pause, Next and Previous through OS media controls",
                ),
                (
                    "Catalog search",
                    "Tracks, albums, artists and playlists when Spotify API credentials are set",
                ),
                (
                    "Open and links",
                    "Open Spotify, the web player, Liked Songs and Spotify links",
                ),
            ],
        ),
        builtin_extension(
            "github",
            "GitHub",
            "Search repositories, issues and pull requests, and review notifications.",
            "code",
            &["github", "gh"],
            "Search repositories; use issues, prs, users or code as prefixes",
            ExtensionKind::GitHub,
            &[ExtensionPermission::OpenLinks, ExtensionPermission::Network],
            &[
                (
                    "Your GitHub",
                    "My pull requests, My issues, Notifications and My repositories",
                ),
                (
                    "Search",
                    "Repositories, issues, pull requests, users and code",
                ),
                (
                    "Quick open",
                    "owner/repo, owner/repo#123, @user and github.com links",
                ),
                (
                    "Actions",
                    "Open in browser, copy URLs and clone URLs, open repo issues/pulls",
                ),
            ],
        ),
        builtin_extension(
            "brew",
            "Homebrew",
            "Search, install, upgrade and inspect Homebrew formulae and casks.",
            "terminal",
            &["brew", "homebrew"],
            "Search formulae; try installed, upgrades, install, info or uninstall",
            ExtensionKind::Brew,
            &[
                ExtensionPermission::OpenLinks,
                ExtensionPermission::RunLocalCommands,
            ],
            &[
                (
                    "Search",
                    "brew search with interactive formula and cask rows",
                ),
                (
                    "Installed and upgrades",
                    "Parse brew list/outdated into rows; upgrade or uninstall from Ctrl K",
                ),
                (
                    "Install and inspect",
                    "brew install, info and uninstall with streamed output",
                ),
                ("Maintenance", "Update, Upgrade All, Doctor and Clean Up"),
            ],
        ),
    ]
}

fn load_state(extensions_dir: &Path, warnings: &mut Vec<String>) -> ExtensionState {
    let path = extensions_dir.join(EXTENSION_STATE_FILE);
    let mut file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return ExtensionState::default();
        }
        Err(error) => {
            warnings.push(format!(
                "Extension settings could not be opened and defaults were used: {error}"
            ));
            return ExtensionState::default();
        }
    };
    let mut content = String::new();
    if let Err(error) = file
        .by_ref()
        .take(MAX_MANIFEST_BYTES.saturating_add(1))
        .read_to_string(&mut content)
    {
        warnings.push(format!(
            "Extension settings could not be read and defaults were used: {error}"
        ));
        return ExtensionState::default();
    }
    if content.len() as u64 > MAX_MANIFEST_BYTES {
        warnings.push("Extension settings were too large and were ignored.".to_owned());
        return ExtensionState::default();
    }
    match serde_json::from_str::<ExtensionState>(&content) {
        Ok(state) if state.schema_version == EXTENSION_STATE_SCHEMA_VERSION => state,
        Ok(state) => {
            warnings.push(format!(
                "Extension settings use unsupported schema_version {} and were ignored.",
                state.schema_version
            ));
            ExtensionState::default()
        }
        Err(error) => {
            warnings.push(format!(
                "Extension settings were not valid JSON and were ignored: {error}"
            ));
            ExtensionState::default()
        }
    }
}

fn load_user_extensions(
    extensions_dir: &Path,
    extensions: &mut Vec<InstalledExtension>,
    triggers: &mut BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) {
    let entries = match fs::read_dir(extensions_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            warnings.push(format!("Could not read the extensions directory: {error}"));
            return;
        }
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.')
                || name.eq_ignore_ascii_case(EXTENSION_STATE_FILE)
                || !path.is_file()
                || !path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("json"))
            {
                return None;
            }
            Some((name, path))
        })
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    if files.len() > MAX_INSTALLED_EXTENSIONS {
        warnings.push(format!(
            "Only the first {MAX_INSTALLED_EXTENSIONS} extension manifests were loaded; {} extra file(s) were ignored.",
            files.len() - MAX_INSTALLED_EXTENSIONS
        ));
        files.truncate(MAX_INSTALLED_EXTENSIONS);
    }
    for (name, path) in files {
        match read_manifest(&path) {
            Ok(mut manifest) => {
                if extensions
                    .iter()
                    .any(|extension| extension.id == manifest.id)
                {
                    warnings.push(format!(
                        "{name}: id “{}” is already installed; this manifest was skipped.",
                        manifest.id
                    ));
                    continue;
                }
                if triggers.contains_key(&manifest.id) {
                    warnings.push(format!(
                        "{name}: trigger “{}” is already in use by another extension; this manifest was skipped.",
                        manifest.id
                    ));
                    continue;
                }
                manifest.keywords.retain(|keyword| {
                    if let Some(owner) = triggers.get(keyword) {
                        warnings.push(format!(
                            "{name}: keyword “{keyword}” is already used by {owner} and was ignored."
                        ));
                        false
                    } else {
                        true
                    }
                });
                triggers.insert(manifest.id.clone(), manifest.id.clone());
                for keyword in &manifest.keywords {
                    triggers.insert(keyword.clone(), manifest.id.clone());
                }
                let summaries = manifest.command_summaries();
                let permissions = manifest.permissions();
                let placeholder = format!("Search {}…", manifest.name);
                extensions.push(InstalledExtension {
                    id: manifest.id.clone(),
                    name: manifest.name.clone(),
                    version: manifest.version.clone(),
                    description: manifest.description.clone(),
                    author: manifest.author.clone(),
                    icon: manifest.icon.clone(),
                    keywords: manifest.keywords.clone(),
                    placeholder,
                    kind: ExtensionKind::Declarative,
                    source: ExtensionSource::User(path),
                    enabled: false,
                    permissions,
                    commands: summaries,
                    manifest: Some(manifest),
                });
            }
            Err(error) => warnings.push(format!("{name}: {error}")),
        }
    }
}

fn read_manifest(path: &Path) -> Result<ExtensionManifest, String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("could not inspect manifest: {error}"))?;
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err(format!(
            "manifest is larger than {MAX_MANIFEST_BYTES} bytes and was skipped"
        ));
    }
    let mut file =
        fs::File::open(path).map_err(|error| format!("could not open manifest: {error}"))?;
    let mut content = String::new();
    file.by_ref()
        .take(MAX_MANIFEST_BYTES.saturating_add(1))
        .read_to_string(&mut content)
        .map_err(|error| format!("manifest is not valid UTF-8: {error}"))?;
    if content.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(format!(
            "manifest is larger than {MAX_MANIFEST_BYTES} bytes and was skipped"
        ));
    }
    ExtensionManifest::parse(&content)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIKI: &str = r#"{
        "schema_version": 1,
        "id": "wikipedia",
        "name": "Wikipedia",
        "version": "1.0.0",
        "description": "Search Wikipedia in your browser.",
        "keywords": ["wiki"],
        "commands": [
            {
                "id": "search",
                "title": "Search Wikipedia for {query}",
                "requires_query": true,
                "action": { "type": "open_url", "url": "https://en.wikipedia.org/w/index.php?search={query}" }
            },
            {
                "id": "home",
                "title": "Open Wikipedia",
                "keywords": ["encyclopedia"],
                "action": { "type": "open_url", "url": "https://en.wikipedia.org/" }
            }
        ]
    }"#;

    #[test]
    fn builtins_are_loaded_enabled_with_stable_commands() {
        let dir = tempfile::tempdir().unwrap();
        let host = ExtensionHost::load(dir.path());
        let ids: Vec<&str> = host
            .extensions()
            .iter()
            .map(|ext| ext.id.as_str())
            .collect();
        assert_eq!(ids, ["color", "spotify", "github", "brew"]);
        assert!(host.warnings().is_empty());
        assert!(host.extensions().iter().all(|ext| ext.enabled));
        let commands = host.commands();
        assert_eq!(commands[0].id.as_str(), EXTENSION_MANAGE_COMMAND_ID);
        assert_eq!(commands.len(), 5);
        assert!(commands.iter().all(|command| matches!(
            &command.kind,
            CommandKind::Feature { namespace } if namespace == EXTENSION_NAMESPACE
        )));
        assert!(host.trigger("Colour").is_some_and(|ext| ext.id == "color"));
        assert!(host.trigger("gh").is_some_and(|ext| ext.id == "github"));
        assert!(host.trigger("brew").is_some_and(|ext| ext.id == "brew"));
    }

    #[test]
    fn builtins_query_the_expected_surfaces() {
        let dir = tempfile::tempdir().unwrap();
        let host = ExtensionHost::load(dir.path());
        let color = host.query("color", "ff6600").unwrap();
        assert_eq!(color.results[0].title, "#FF6600");
        let github = host.query("github", "ansalabs/ansa").unwrap();
        assert_eq!(github.results.len(), 3);
        let spotify = host.query("spotify", "Daft Punk").unwrap();
        assert_eq!(spotify.results.len(), 2);
        assert!(matches!(
            &spotify.results[0].action,
            ExtensionAction::OpenUri { uri } if uri.starts_with("spotify:search:")
        ));
        assert!(host.query("missing", "").is_err());
    }

    #[test]
    fn spotify_login_prompt_flag_defaults_false_and_persists() {
        let dir = tempfile::tempdir().unwrap();
        let mut host = ExtensionHost::load(dir.path());
        assert!(!host.spotify_login_prompted());
        host.mark_spotify_login_prompted().unwrap();
        assert!(host.spotify_login_prompted());
        let reloaded = ExtensionHost::load(dir.path());
        assert!(reloaded.spotify_login_prompted());
        assert!(reloaded.spotify_session().is_none());
    }

    #[test]
    fn user_manifests_load_disabled_and_enable_persists() {
        let dir = tempfile::tempdir().unwrap();
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        fs::write(ext_dir.join("wikipedia.json"), WIKI).unwrap();

        let mut host = ExtensionHost::load(dir.path());
        assert!(host.warnings().is_empty(), "{:?}", host.warnings());
        let wiki = host.extension("wikipedia").unwrap();
        assert!(!wiki.enabled);
        assert!(wiki.is_user_installed());
        assert!(host.trigger("wiki").is_none());
        assert!(host.query("wikipedia", "rust").is_err());
        assert_eq!(host.commands().len(), 5);

        host.set_enabled("wikipedia", true).unwrap();
        assert!(
            host.trigger("wiki")
                .is_some_and(|ext| ext.id == "wikipedia")
        );
        assert_eq!(host.commands().len(), 6);
        let output = host.query("wikipedia", "rust").unwrap();
        assert_eq!(output.results.len(), 1);
        assert_eq!(output.results[0].id, "search");
        assert_eq!(
            output.results[0].action,
            ExtensionAction::OpenUrl {
                url: "https://en.wikipedia.org/w/index.php?search=rust".to_owned()
            }
        );
        let home = host.query("wikipedia", "").unwrap();
        // The requires_query command is hidden until text is entered.
        assert_eq!(home.results.len(), 1);
        assert_eq!(home.results[0].id, "home");

        let reloaded = ExtensionHost::load(dir.path());
        assert!(reloaded.extension("wikipedia").unwrap().enabled);
        assert_eq!(
            reloaded.query("wikipedia", "c++").unwrap().results[0].action,
            ExtensionAction::OpenUrl {
                url: "https://en.wikipedia.org/w/index.php?search=c%2B%2B".to_owned()
            }
        );
    }

    #[test]
    fn invalid_manifests_are_reported_without_blocking_others() {
        let dir = tempfile::tempdir().unwrap();
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        fs::write(ext_dir.join("a-broken.json"), "{ not json").unwrap();
        fs::write(ext_dir.join("b-wiki.json"), WIKI).unwrap();
        fs::write(ext_dir.join("c-wiki-copy.json"), WIKI).unwrap();
        let host = ExtensionHost::load(dir.path());
        assert_eq!(host.extensions().len(), 5);
        assert_eq!(host.warnings().len(), 2, "{:?}", host.warnings());
        assert!(host.warnings()[0].starts_with("a-broken.json:"));
        assert!(host.warnings()[1].contains("already installed"));
        assert!(host.extension("wikipedia").is_some());
    }

    #[test]
    fn keyword_conflicts_are_dropped_with_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        let manifest = WIKI.replace(
            r#""keywords": ["wiki"]"#,
            r#""keywords": ["wiki", "color"]"#,
        );
        fs::write(ext_dir.join("wiki.json"), manifest).unwrap();
        let host = ExtensionHost::load(dir.path());
        let wiki = host.extension("wikipedia").unwrap();
        assert_eq!(wiki.keywords, ["wiki"]);
        assert_eq!(host.warnings().len(), 1);
        assert!(host.warnings()[0].contains("“color”"));
        assert!(host.trigger("color").is_some_and(|ext| ext.id == "color"));
    }

    #[test]
    fn disabling_builtins_hides_commands_and_triggers() {
        let dir = tempfile::tempdir().unwrap();
        let mut host = ExtensionHost::load(dir.path());
        host.set_enabled("nope", true).unwrap_err();
        host.set_enabled("color", false).unwrap();
        assert!(host.trigger("color").is_none());
        assert!(host.query("color", "ff0000").is_err());
        assert_eq!(host.commands().len(), 4);
        assert_eq!(host.filter("color")[0].id, "color");
        assert_eq!(host.filter("").len(), 4);
        assert!(host.filter("zzzz").is_empty());
        let reloaded = ExtensionHost::load(dir.path());
        assert!(!reloaded.extension("color").unwrap().enabled);
    }

    #[test]
    fn corrupt_state_falls_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        fs::write(ext_dir.join(EXTENSION_STATE_FILE), "{bad").unwrap();
        let host = ExtensionHost::load(dir.path());
        assert_eq!(host.warnings().len(), 1);
        assert!(host.extensions().iter().all(|ext| ext.enabled));
        fs::write(
            ext_dir.join(EXTENSION_STATE_FILE),
            r#"{"schema_version":99}"#,
        )
        .unwrap();
        let host = ExtensionHost::load(dir.path());
        assert!(host.warnings()[0].contains("unsupported schema_version"));
    }

    #[test]
    fn oversized_and_wrong_type_manifests_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        fs::write(
            ext_dir.join("big.json"),
            vec![b' '; (MAX_MANIFEST_BYTES + 1) as usize],
        )
        .unwrap();
        fs::write(ext_dir.join("txt.txt"), WIKI).unwrap();
        fs::create_dir_all(ext_dir.join("nested.json")).unwrap();
        let host = ExtensionHost::load(dir.path());
        assert_eq!(host.extensions().len(), 4);
        assert_eq!(host.warnings().len(), 1);
        assert!(host.warnings()[0].contains("larger than"));
    }

    #[test]
    fn saved_colors_toggle_appear_in_color_query_and_persist() {
        let dir = tempfile::tempdir().unwrap();
        let mut host = ExtensionHost::load(dir.path());
        assert!(host.saved_colors().is_empty());
        assert!(host.toggle_saved_color("#ff6600", "Orange").unwrap());
        assert_eq!(host.saved_colors().len(), 1);
        assert_eq!(host.saved_colors()[0].hex, "#FF6600");
        let empty = host.query("color", "").unwrap();
        assert_eq!(empty.results[0].section.as_deref(), Some("Saved Colors"));
        assert_eq!(empty.results[0].title, "#FF6600");
        assert!(empty.results[0].secondary_actions[0].label == "Remove from Favorites");
        let saved_query = host.query("color", "#ff6600").unwrap();
        assert_eq!(
            saved_query.results[0].secondary_actions[0].label,
            "Remove from Favorites"
        );

        let mut reloaded = ExtensionHost::load(dir.path());
        assert_eq!(reloaded.saved_colors().len(), 1);
        assert!(!reloaded.toggle_saved_color("#FF6600", "Orange").unwrap());
        assert!(reloaded.saved_colors().is_empty());
        assert!(reloaded.toggle_saved_color("not-a-color", "x").is_err());
        let after = ExtensionHost::load(dir.path());
        assert!(after.saved_colors().is_empty());
    }

    #[test]
    fn legacy_state_without_saved_colors_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        fs::write(
            ext_dir.join(EXTENSION_STATE_FILE),
            r#"{"schema_version":1,"enabled":{"color":false}}"#,
        )
        .unwrap();
        let host = ExtensionHost::load(dir.path());
        assert!(host.warnings().is_empty());
        assert!(!host.extension("color").unwrap().enabled);
        assert!(host.saved_colors().is_empty());
    }

    #[test]
    fn oversized_output_is_bounded() {
        let output = bound_output(ExtensionOutput {
            results: (0..80)
                .map(|index| ExtensionResult {
                    id: index.to_string(),
                    title: "a".repeat(300),
                    subtitle: String::new(),
                    badge: "toolongbadge".to_owned(),
                    detail: "d".repeat(5000),
                    target: "t".repeat(5000),
                    swatch: None,
                    section: None,
                    action: ExtensionAction::Copy {
                        text: String::new(),
                    },
                    secondary_actions: Vec::new(),
                })
                .collect(),
            notice: None,
        });
        assert_eq!(output.results.len(), 64);
        assert!(output.results[0].title.chars().count() <= 96);
        assert!(output.results[0].detail.chars().count() <= 1024);
        assert!(output.results[0].target.chars().count() <= 2048);
        assert_eq!(output.results[0].badge, "toolongb");
    }
}
