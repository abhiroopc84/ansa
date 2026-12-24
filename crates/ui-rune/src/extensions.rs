//! Desktop integration for the declarative extension host.
//!
//! The core crate (`ansa-extensions`) produces inert results. This module owns
//! the UI-facing mode state, opens links/app URIs through the platform API,
//! copies text through the launcher clipboard writer, runs Homebrew commands
//! with the supervised script runner and schedules first-party API requests on
//! background threads.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ansa_extensions::{
    CatalogEntry, CatalogPackage, ExtensionAction, ExtensionHost, ExtensionOutput, ExtensionResult,
    InstalledExtension, RemoteLoad, RunOutcome,
};
use ansa_scripts::{RunId, Script, ScriptEvent, ScriptId};
use rune::{TextEdit, Tx};

use crate::Launcher;
use crate::extensions_remote::{
    CatalogLoadOutcome, RemoteOutcome, SpotifyLoginOutcome, complete_spotify_login,
    download_catalog_package, fetch_extension_catalog, fetch_remote, prepare_spotify_login,
    spotify_logout,
};
use crate::features::FeatureMode;

/// Maximum console lines retained for one extension run.
pub(crate) const MAX_EXTENSION_CONSOLE_LINES: usize = 200;
/// Maximum stdout lines used to parse a loader result.
const MAX_RUN_STDOUT_LINES: usize = 2000;
/// Debounce before an automatic remote search starts.
const REMOTE_DEBOUNCE: Duration = Duration::from_millis(350);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExtensionConsoleKind {
    Info,
    Stdout,
    Stderr,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExtensionConsoleLine {
    pub(crate) kind: ExtensionConsoleKind,
    pub(crate) text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExtensionActiveRun {
    pub(crate) run_id: u64,
    pub(crate) label: String,
}

/// A debounced remote search waiting for its timer.
#[derive(Debug, Clone)]
pub(crate) struct PendingRemote {
    pub(crate) id: u64,
    pub(crate) load: RemoteLoad,
    pub(crate) due: Instant,
}

/// A remote request currently running on a worker thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveRemote {
    pub(crate) id: u64,
    pub(crate) label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExtensionView {
    Manager,
    Detail { id: String },
}

/// Remote extension catalog state shown when browsing official extensions.
#[derive(Debug, Clone, Default)]
pub(crate) struct ExtensionStore {
    pub(crate) entries: Vec<CatalogEntry>,
    pub(crate) base_url: String,
    pub(crate) selected: usize,
    pub(crate) loading: bool,
    pub(crate) pending_install: Option<String>,
    pub(crate) notice: Option<String>,
}

/// How the root query should enter the extension surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExtensionEntry {
    Manager { filter: String },
    Detail { id: String, query: String },
}

/// Presentation and run state for the Extensions feature surface.
#[derive(Debug, Clone)]
pub(crate) struct ExtensionMode {
    pub(crate) view: ExtensionView,
    pub(crate) query: String,
    pub(crate) results: Vec<ExtensionResult>,
    pub(crate) all_results: Vec<ExtensionResult>,
    pub(crate) section_filter: Option<String>,
    pub(crate) filter_open: bool,
    pub(crate) selected: usize,
    pub(crate) row_count: usize,
    pub(crate) notice: Option<String>,
    pub(crate) console: VecDeque<ExtensionConsoleLine>,
    pub(crate) active_run: Option<ExtensionActiveRun>,
    pub(crate) pending_remote: Option<PendingRemote>,
    pub(crate) active_remote: Option<ActiveRemote>,
    pub(crate) login_pending: bool,
    pub(crate) login_prompt: bool,
    pub(crate) store: Option<Box<ExtensionStore>>,
    next_request_id: u64,
    pub(crate) run_completion: Option<RunOutcome>,
    pub(crate) run_program: Option<PathBuf>,
    pub(crate) run_stdout: Vec<String>,
}

impl ExtensionMode {
    pub(crate) fn manager(filter: String) -> Self {
        Self {
            view: ExtensionView::Manager,
            query: filter,
            results: Vec::new(),
            all_results: Vec::new(),
            section_filter: None,
            filter_open: false,
            selected: 0,
            row_count: 0,
            notice: None,
            console: VecDeque::new(),
            active_run: None,
            pending_remote: None,
            active_remote: None,
            login_pending: false,
            login_prompt: false,
            store: None,
            next_request_id: 0,
            run_completion: None,
            run_program: None,
            run_stdout: Vec::new(),
        }
    }

    pub(crate) fn detail(id: String) -> Self {
        Self {
            view: ExtensionView::Detail { id },
            query: String::new(),
            results: Vec::new(),
            all_results: Vec::new(),
            section_filter: None,
            filter_open: false,
            selected: 0,
            row_count: 0,
            notice: None,
            console: VecDeque::new(),
            active_run: None,
            pending_remote: None,
            active_remote: None,
            login_pending: false,
            login_prompt: false,
            store: None,
            next_request_id: 0,
            run_completion: None,
            run_program: None,
            run_stdout: Vec::new(),
        }
    }

    pub(crate) fn is_manager(&self) -> bool {
        matches!(self.view, ExtensionView::Manager)
    }

    pub(crate) fn extension_id(&self) -> Option<&str> {
        match &self.view {
            ExtensionView::Manager => None,
            ExtensionView::Detail { id } => Some(id),
        }
    }

    pub(crate) fn select(&mut self, delta: i32) {
        if self.row_count == 0 {
            self.selected = 0;
            return;
        }
        let last = self.row_count.saturating_sub(1) as i64;
        let next = (self.selected as i64 + i64::from(delta)).clamp(0, last);
        self.selected = next as usize;
    }

    pub(crate) fn select_index(&mut self, index: usize) {
        if self.row_count == 0 {
            self.selected = 0;
        } else {
            self.selected = index.min(self.row_count - 1);
        }
    }

    pub(crate) fn selected_result(&self) -> Option<&ExtensionResult> {
        self.results.get(self.selected)
    }

    pub(crate) fn is_running(&self) -> bool {
        self.active_run.is_some()
    }

    pub(crate) fn push_console(&mut self, kind: ExtensionConsoleKind, text: String) {
        self.console.push_back(ExtensionConsoleLine { kind, text });
        while self.console.len() > MAX_EXTENSION_CONSOLE_LINES {
            self.console.pop_front();
        }
    }

    fn next_request(&mut self) -> u64 {
        self.next_request_id = self.next_request_id.wrapping_add(1).max(1);
        self.next_request_id
    }
}

fn load_detail(host: &ExtensionHost, mode: &mut ExtensionMode) {
    let ExtensionView::Detail { id } = &mode.view else {
        return;
    };
    let output = match host.query(id, &mode.query) {
        Ok(output) => output,
        Err(error) => ExtensionOutput {
            results: Vec::new(),
            notice: Some(error),
        },
    };
    mode.all_results = output.results;
    mode.notice = output.notice;
    mode.section_filter = None;
    mode.filter_open = false;
    mode.selected = 0;
    apply_section_filter(mode);
}

/// Recomputes the visible result list from the current section filter.
fn apply_section_filter(mode: &mut ExtensionMode) {
    mode.results = match &mode.section_filter {
        Some(section) => mode
            .all_results
            .iter()
            .filter(|result| result.section.as_deref() == Some(section.as_str()))
            .cloned()
            .collect(),
        None => mode.all_results.clone(),
    };
    mode.row_count = mode.results.len();
    if mode.row_count == 0 {
        mode.selected = 0;
    } else {
        mode.selected = mode.selected.min(mode.row_count - 1);
    }
}

/// Reloads local results and schedules (or cancels) an automatic remote search.
fn refresh_detail(host: &ExtensionHost, mode: &mut ExtensionMode, now: Instant) {
    if mode.is_running() {
        return;
    }
    mode.console.clear();
    mode.run_completion = None;
    mode.run_program = None;
    mode.run_stdout.clear();
    load_detail(host, mode);
    mode.pending_remote = None;
    mode.active_remote = None;
    let plan = mode
        .extension_id()
        .and_then(|id| host.plan_remote_search(id, &mode.query));
    if let Some(load) = plan {
        let id = mode.next_request();
        mode.pending_remote = Some(PendingRemote {
            id,
            load,
            due: now + REMOTE_DEBOUNCE,
        });
    }
}

/// Converts completed Homebrew loader output into interactive rows.
fn finalize_run_output(
    outcome: RunOutcome,
    program: &std::path::Path,
    stdout: &[String],
) -> Option<(Vec<ExtensionResult>, String, String)> {
    match outcome {
        RunOutcome::ShowOutput => None,
        RunOutcome::Installed => {
            let rows = ansa_extensions::parse_installed(stdout, program, false);
            let notice = if rows.is_empty() {
                "No installed formulae were reported.".to_owned()
            } else {
                format!(
                    "{} installed formula(e). Enter runs brew info; Ctrl K upgrades or uninstalls.",
                    rows.len()
                )
            };
            Some((rows, notice, "Installed formulae loaded".to_owned()))
        }
        RunOutcome::InstalledCasks => {
            let rows = ansa_extensions::parse_installed(stdout, program, true);
            let notice = if rows.is_empty() {
                "No installed casks were reported.".to_owned()
            } else {
                format!(
                    "{} installed cask(s). Enter runs brew info; Ctrl K upgrades or uninstalls.",
                    rows.len()
                )
            };
            Some((rows, notice, "Installed casks loaded".to_owned()))
        }
        RunOutcome::Outdated => {
            let rows = ansa_extensions::parse_outdated(stdout, program);
            let notice = if rows.is_empty() {
                "Everything is up to date — no outdated packages.".to_owned()
            } else {
                format!(
                    "{} outdated package(s). Enter upgrades; Ctrl K opens info or uninstalls.",
                    rows.len()
                )
            };
            Some((rows, notice, "Outdated packages loaded".to_owned()))
        }
        RunOutcome::Search => {
            let rows = ansa_extensions::parse_search(stdout, program);
            let notice = if rows.is_empty() {
                "No formulae or casks matched this search.".to_owned()
            } else {
                format!(
                    "{} match(es). Enter runs brew info; Ctrl K installs or opens the Homebrew page.",
                    rows.len()
                )
            };
            Some((rows, notice, "Homebrew search loaded".to_owned()))
        }
    }
}

impl Launcher {
    /// Recognizes the Extensions manager words and direct extension triggers
    /// while typing in the root search field.
    pub(crate) fn extension_entry(&self, query: &str) -> Option<ExtensionEntry> {
        let (head, rest) = match query.split_once(' ') {
            Some((head, rest)) => (head, Some(rest)),
            None => (query, None),
        };
        let head_lower = head.to_ascii_lowercase();
        if matches!(head_lower.as_str(), "extensions" | "extension" | "ext") {
            return Some(ExtensionEntry::Manager {
                filter: rest.unwrap_or_default().to_owned(),
            });
        }
        let rest = rest?;
        let extension = self.extensions.trigger(&head_lower)?;
        Some(ExtensionEntry::Detail {
            id: extension.id.clone(),
            query: rest.to_owned(),
        })
    }

    fn manager_mode(&self, filter: &str) -> ExtensionMode {
        let mut mode = ExtensionMode::manager(filter.to_owned());
        let installed = self.extensions.filter(filter).len();
        // Row 0 is always the "Browse Extensions" store entry.
        mode.row_count = installed + 1;
        mode.selected = if installed > 0 { 1 } else { 0 };
        mode
    }

    fn detail_mode(&self, id: &str, query: &str) -> Option<ExtensionMode> {
        let extension = self.extensions.extension(id)?;
        if !extension.enabled {
            return None;
        }
        let mut mode = ExtensionMode::detail(id.to_owned());
        mode.query = query.to_owned();
        refresh_detail(&self.extensions, &mut mode, Instant::now());
        Some(mode)
    }

    /// Applies a root-query extension entry, replacing any active surface.
    pub(crate) fn open_extension_entry(&mut self, entry: ExtensionEntry, tx: &mut Tx) -> bool {
        self.ensure_local_services();
        match entry {
            ExtensionEntry::Manager { filter } => {
                let mode = self.manager_mode(&filter);
                self.apply_extension_mode(mode, tx);
                self.status = format!(
                    "Extensions · {} installed",
                    self.extensions.extensions().len()
                );
                true
            }
            ExtensionEntry::Detail { id, query } => {
                let Some(mode) = self.detail_mode(&id, &query) else {
                    self.status =
                        "That extension is disabled. Open Extensions to enable it.".to_owned();
                    return false;
                };
                let title = self
                    .extensions
                    .extension(&id)
                    .map(|extension| extension.name.clone())
                    .unwrap_or_else(|| id.clone());
                self.apply_extension_mode(mode, tx);
                self.status = format!("{title} · {}", self.extension_placeholder());
                true
            }
        }
    }

    fn apply_extension_mode(&mut self, mut mode: ExtensionMode, tx: &mut Tx) {
        self.leave_feature_mode();
        self.panel = None;
        self.detail = None;
        self.setup = None;
        self.ensure_local_services();
        if matches!(&mode.view, ExtensionView::Detail { id } if id == "spotify")
            && self.extensions.spotify_session().is_none()
            && !self.extensions.spotify_login_prompted()
        {
            mode.login_prompt = true;
        }
        let query = mode.query.clone();
        self.local.mode = Some(FeatureMode::Extensions(mode));
        self.feature_edit = TextEdit::new(query);
        self.feature_edit.focused = true;
        self.query.focused = false;
        self.query.replace_text("");
        self.engine.set_query("");
        self.emoji_query = None;
        tx.focus("feature-search", false);
        self.sync_window_height(tx);
    }

    pub(crate) fn extension_placeholder(&self) -> String {
        match self.local.mode.as_ref() {
            Some(FeatureMode::Extensions(mode)) => match &mode.view {
                ExtensionView::Manager => "Search extensions…".to_owned(),
                ExtensionView::Detail { id } => self
                    .extensions
                    .extension(id)
                    .map(|extension| extension.placeholder.clone())
                    .unwrap_or_else(|| "Search extension…".to_owned()),
            },
            _ => "Search extensions…".to_owned(),
        }
    }

    /// Recomputes manager filtering or detail results after `feature_edit`
    /// changes, and schedules debounced remote searches for GitHub/Spotify.
    pub(crate) fn refresh_extension_mode(&mut self, query: String) {
        let Launcher {
            extensions, local, ..
        } = self;
        let Some(FeatureMode::Extensions(mode)) = local.mode.as_mut() else {
            return;
        };
        mode.query = query;
        if mode.is_manager() {
            mode.row_count = if let Some(store) = &mode.store {
                store.entries.len()
            } else {
                extensions.filter(&mode.query).len() + 1
            };
            mode.notice = None;
            mode.pending_remote = None;
            mode.active_remote = None;
            mode.selected = mode.selected.min(mode.row_count.saturating_sub(1));
        } else {
            refresh_detail(extensions, mode, Instant::now());
        }
    }

    /// Enters the Extensions manager surface with an optional filter.
    pub(crate) fn enter_extension_manager(&mut self, filter: &str, tx: &mut Tx) {
        self.ensure_local_services();
        let mode = self.manager_mode(filter);
        self.apply_extension_mode(mode, tx);
        self.status = format!(
            "Extensions · {} installed",
            self.extensions.extensions().len()
        );
    }

    /// Opens one enabled extension. Returns false when it is missing or disabled.
    pub(crate) fn enter_extension_detail(&mut self, id: &str, query: &str, tx: &mut Tx) -> bool {
        self.ensure_local_services();
        let Some(mode) = self.detail_mode(id, query) else {
            self.status = "That extension is disabled. Open Extensions to enable it.".to_owned();
            return false;
        };
        let title = self
            .extensions
            .extension(id)
            .map(|extension| extension.name.clone())
            .unwrap_or_else(|| id.to_owned());
        self.apply_extension_mode(mode, tx);
        self.status = format!("{title} · {}", self.extension_placeholder());
        true
    }

    /// Executes a root-search extension command (`extension:manage` or
    /// `extension:<id>`).
    pub(crate) fn open_extension_command(&mut self, id: &str, tx: &mut Tx) {
        if id == "manage" {
            self.enter_extension_manager("", tx);
        } else if !self.enter_extension_detail(id, "", tx) {
            self.status = "That extension is unavailable. Open Extensions to check it.".to_owned();
        }
    }

    pub(crate) fn selected_manager_extension(&self) -> Option<InstalledExtension> {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref() else {
            return None;
        };
        if !mode.is_manager() || mode.store.is_some() || mode.selected == 0 {
            return None;
        }
        self.extensions
            .filter(&mode.query)
            .get(mode.selected - 1)
            .map(|extension| (*extension).clone())
    }

    /// Currently selected entry in the remote extension store.
    pub(crate) fn selected_catalog_entry(&self) -> Option<CatalogEntry> {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref() else {
            return None;
        };
        let store = mode.store.as_ref()?;
        store.entries.get(store.selected).cloned()
    }

    pub(crate) fn extension_copy_value(&self) -> Option<String> {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref() else {
            return None;
        };
        match &mode.view {
            ExtensionView::Manager => self
                .selected_manager_extension()
                .map(|extension| extension.id),
            ExtensionView::Detail { .. } => {
                mode.selected_result().map(|result| result.target.clone())
            }
        }
    }

    /// Primary action for the extension surface (Enter, click, or Actions →
    /// Primary). In the manager, enabled rows open and disabled rows enable; in
    /// a detail view, results execute and a running command is cancelled.
    pub(crate) fn activate_extension(&mut self, tx: &mut Tx) {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref() else {
            return;
        };
        if mode.is_running() {
            self.cancel_extension_run();
            return;
        }
        if mode.store.is_some() {
            self.activate_store_entry(tx);
            return;
        }
        let view = mode.view.clone();
        let selected = mode.selected;
        match view {
            ExtensionView::Manager => {
                if selected == 0 {
                    self.open_extension_store();
                    return;
                }
                let Some(extension) = self.selected_manager_extension() else {
                    self.status = "No extension selected".to_owned();
                    return;
                };
                if extension.enabled {
                    self.enter_extension_detail(&extension.id, "", tx);
                } else {
                    self.set_extension_enabled(&extension.id, true);
                }
            }
            ExtensionView::Detail { .. } => {
                let result = match self.local.mode.as_ref() {
                    Some(FeatureMode::Extensions(mode)) => mode.selected_result().cloned(),
                    _ => None,
                };
                let Some(result) = result else {
                    if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref()
                        && let Some(notice) = mode.notice.clone()
                    {
                        self.status = notice;
                    }
                    return;
                };
                self.execute_extension_result(result);
            }
        }
    }

    fn set_extension_enabled(&mut self, id: &str, enabled: bool) {
        match self.extensions.set_enabled(id, enabled) {
            Ok(()) => {
                let name = self
                    .extensions
                    .extension(id)
                    .map(|extension| extension.name.clone())
                    .unwrap_or_else(|| id.to_owned());
                let query = match self.local.mode.as_ref() {
                    Some(FeatureMode::Extensions(mode)) => mode.query.clone(),
                    _ => String::new(),
                };
                self.refresh_extension_mode(query);
                self.rebuild_feature_providers();
                self.resync_search();
                self.status = format!("{name} {}", if enabled { "enabled" } else { "disabled" });
            }
            Err(error) => self.status = error,
        }
    }

    /// Actions → Enable/Disable. Disabling the extension currently open
    /// returns to the manager so a disabled extension is never left active.
    pub(crate) fn toggle_selected_extension(&mut self, tx: &mut Tx) {
        let target = match self.local.mode.as_ref() {
            Some(FeatureMode::Extensions(mode)) => match &mode.view {
                ExtensionView::Manager => self
                    .selected_manager_extension()
                    .map(|extension| (extension.id, !extension.enabled, false)),
                ExtensionView::Detail { id } => self
                    .extensions
                    .extension(id)
                    .map(|extension| (extension.id.clone(), !extension.enabled, true)),
            },
            _ => None,
        };
        let Some((id, enabled, was_detail)) = target else {
            self.status = "No extension selected".to_owned();
            return;
        };
        self.set_extension_enabled(&id, enabled);
        if was_detail {
            self.enter_extension_manager("", tx);
        }
    }

    /// Reloads manifests and state from disk and updates search providers.
    pub(crate) fn reload_extensions(&mut self, tx: &mut Tx) {
        let detail = match self.local.mode.as_ref() {
            Some(FeatureMode::Extensions(mode)) => match &mode.view {
                ExtensionView::Manager => None,
                ExtensionView::Detail { id } => Some((id.clone(), mode.query.clone())),
            },
            _ => None,
        };
        self.extensions.reload();
        if let Some((id, query)) = detail {
            let usable = self
                .extensions
                .extension(&id)
                .is_some_and(|extension| extension.enabled);
            if usable {
                self.refresh_extension_mode(query);
            } else {
                self.enter_extension_manager("", tx);
            }
        } else {
            let query = match self.local.mode.as_ref() {
                Some(FeatureMode::Extensions(mode)) => mode.query.clone(),
                _ => String::new(),
            };
            self.refresh_extension_mode(query);
        }
        let warnings: Vec<String> = self.extensions.warnings().to_vec();
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut()
            && mode.is_manager()
        {
            mode.notice = if warnings.is_empty() {
                None
            } else {
                Some(format!(
                    "{} manifest or settings warning(s): {}",
                    warnings.len(),
                    warnings.join(" · ")
                ))
            };
        }
        self.rebuild_feature_providers();
        self.resync_search();
        let enabled = self
            .extensions
            .extensions()
            .iter()
            .filter(|extension| extension.enabled)
            .count();
        self.status = format!(
            "Extensions reloaded · {} installed · {enabled} enabled{}",
            self.extensions.extensions().len(),
            if warnings.is_empty() {
                String::new()
            } else {
                format!(" · {} warning(s)", warnings.len())
            }
        );
    }

    // ----- Official extension catalog -------------------------------------

    /// Opens the remote extension store and starts loading its catalog index.
    pub(crate) fn open_extension_store(&mut self) {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() else {
            return;
        };
        if !mode.is_manager() {
            return;
        }
        mode.store = Some(Box::new(ExtensionStore {
            loading: true,
            ..ExtensionStore::default()
        }));
        mode.row_count = 0;
        mode.selected = 0;
        mode.notice = None;
        mode.filter_open = false;
        self.status = "Loading extension catalog from useansa/extensions…".to_owned();
        let handle = self.handle.clone();
        std::thread::spawn(move || {
            let outcome = fetch_extension_catalog();
            handle.update(move |launcher, _tx| launcher.finish_catalog_load(outcome));
        });
    }

    fn finish_catalog_load(&mut self, outcome: CatalogLoadOutcome) {
        let status = {
            let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() else {
                return;
            };
            let Some(store) = mode.store.as_mut() else {
                return;
            };
            match outcome {
                CatalogLoadOutcome::Loaded { entries, base_url } => {
                    let count = entries.len();
                    store.entries = entries;
                    store.base_url = base_url;
                    store.loading = false;
                    store.notice = None;
                    store.pending_install = None;
                    store.selected = 0;
                    mode.row_count = count;
                    mode.selected = 0;
                    format!("Extension catalog · {count} available")
                }
                CatalogLoadOutcome::Failed { message } => {
                    store.entries.clear();
                    store.base_url.clear();
                    store.loading = false;
                    store.notice = Some(message.clone());
                    store.pending_install = None;
                    store.selected = 0;
                    mode.row_count = 0;
                    mode.selected = 0;
                    message
                }
            }
        };
        self.status = status;
    }

    /// Returns from the extension store to the installed Extensions manager.
    pub(crate) fn close_extension_store(&mut self) {
        let query = match self.local.mode.as_mut() {
            Some(FeatureMode::Extensions(mode)) if mode.store.is_some() => {
                mode.store = None;
                mode.query.clone()
            }
            _ => return,
        };
        let installed = self.extensions.filter(&query).len();
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.row_count = installed + 1;
            mode.selected = if installed > 0 { 1 } else { 0 };
            mode.notice = None;
        }
        self.status = format!(
            "Extensions · {} installed",
            self.extensions.extensions().len()
        );
    }

    fn activate_store_entry(&mut self, tx: &mut Tx) {
        let Some(entry) = self.selected_catalog_entry() else {
            self.status = "No extension selected".to_owned();
            return;
        };
        if self.extensions.extension(&entry.id).is_some() {
            self.enter_extension_detail(&entry.id, "", tx);
        } else {
            self.install_catalog_entry(entry);
        }
    }

    fn install_catalog_entry(&mut self, entry: CatalogEntry) {
        let base_url = match self.local.mode.as_ref() {
            Some(FeatureMode::Extensions(mode)) => match mode.store.as_ref() {
                Some(store) if store.pending_install.is_some() => {
                    self.status = "An extension install is already in progress".to_owned();
                    return;
                }
                Some(store) if !store.base_url.is_empty() => store.base_url.clone(),
                _ => {
                    self.status = "The extension catalog is not loaded yet".to_owned();
                    return;
                }
            },
            _ => return,
        };
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut()
            && let Some(store) = mode.store.as_mut()
        {
            store.pending_install = Some(entry.id.clone());
            store.notice = Some(format!("Installing {}…", entry.name));
        }
        self.status = format!("Downloading {}…", entry.name);
        let handle = self.handle.clone();
        let id = entry.id.clone();
        std::thread::spawn(move || {
            let outcome = download_catalog_package(&base_url, &entry);
            handle.update(move |launcher, _tx| {
                launcher.finish_catalog_install(&id, outcome);
            });
        });
    }

    fn finish_catalog_install(
        &mut self,
        id: &str,
        outcome: Result<(CatalogPackage, String), String>,
    ) {
        let result = match outcome {
            Ok((_package, raw)) => self.extensions.install_catalog_package(&raw),
            Err(message) => Err(message),
        };
        match result {
            Ok(package) => {
                self.rebuild_feature_providers();
                self.resync_search();
                if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut()
                    && let Some(store) = mode.store.as_mut()
                    && store.pending_install.as_deref() == Some(id)
                {
                    store.pending_install = None;
                    store.notice = Some(format!(
                        "Installed {} v{} from useansa/extensions.",
                        package.name, package.version
                    ));
                    if let Some(index) = store
                        .entries
                        .iter()
                        .position(|entry| entry.id == package.id)
                    {
                        store.selected = index;
                        mode.selected = index;
                    }
                }
                self.status = format!("Installed {} v{}", package.name, package.version);
            }
            Err(message) => {
                if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut()
                    && let Some(store) = mode.store.as_mut()
                    && store.pending_install.as_deref() == Some(id)
                {
                    store.pending_install = None;
                    store.notice = Some(message.clone());
                }
                self.status = message;
            }
        }
    }

    // ----- Homebrew supervised runs -------------------------------------

    fn start_extension_run(
        &mut self,
        label: String,
        program: PathBuf,
        args: Vec<String>,
        outcome: RunOutcome,
    ) -> Result<(), String> {
        while self.local.extension_runner.try_recv().is_some() {}
        let id = ScriptId::new("extension-run").map_err(|error| error.to_string())?;
        let script = Script::new(
            id,
            truncate_label(&label),
            program.to_string_lossy().into_owned(),
        )
        .and_then(|script| script.with_args(args))
        .map_err(|error| error.to_string())?;
        let run = self
            .local
            .extension_runner
            .start(&script)
            .map_err(|error| error.to_string())?;
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.console.clear();
            mode.run_stdout.clear();
            mode.run_completion = Some(outcome);
            mode.run_program = Some(program);
            mode.pending_remote = None;
            mode.active_remote = None;
            mode.push_console(ExtensionConsoleKind::Info, format!("$ {label}"));
            mode.notice = None;
            mode.active_run = Some(ExtensionActiveRun {
                run_id: run.get(),
                label: label.clone(),
            });
        }
        self.local.last_extension_poll = Instant::now();
        self.status = format!("Running {label}");
        Ok(())
    }

    pub(crate) fn cancel_extension_run(&mut self) {
        let active = match self.local.mode.as_ref() {
            Some(FeatureMode::Extensions(mode)) => mode.active_run.clone(),
            _ => None,
        };
        let Some(active) = active else {
            return;
        };
        match self
            .local
            .extension_runner
            .cancel(RunId::from(active.run_id))
        {
            Ok(_) => {
                while self.local.extension_runner.try_recv().is_some() {}
                if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
                    mode.active_run = None;
                    mode.run_completion = None;
                    mode.run_program = None;
                    mode.run_stdout.clear();
                    mode.push_console(
                        ExtensionConsoleKind::Info,
                        format!("{} cancelled", active.label),
                    );
                }
                self.status = format!("{} cancelled", active.label);
            }
            Err(error) => self.status = format!("Cancel failed: {error}"),
        }
    }

    /// Sections available in the current extension result list, in order.
    pub(crate) fn extension_section_options(&self) -> Vec<String> {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref() else {
            return Vec::new();
        };
        let mut sections = Vec::new();
        for result in &mode.all_results {
            if let Some(section) = &result.section
                && !sections.contains(section)
            {
                sections.push(section.clone());
            }
        }
        sections
    }

    pub(crate) fn extension_filter_label(&self) -> String {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref() else {
            return "All".to_owned();
        };
        if let Some(section) = &mode.section_filter {
            return section.clone();
        }
        if mode.extension_id() == Some("github") && !mode.query.trim().is_empty() {
            "All Repositories".to_owned()
        } else {
            "All".to_owned()
        }
    }

    pub(crate) fn toggle_extension_filter(&mut self) {
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut()
            && mode.extension_id().is_some()
        {
            mode.filter_open = !mode.filter_open;
        }
    }

    pub(crate) fn close_extension_filter(&mut self) {
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.filter_open = false;
        }
    }

    pub(crate) fn set_extension_section_filter(&mut self, section: Option<String>) {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() else {
            return;
        };
        mode.section_filter = section;
        mode.filter_open = false;
        mode.selected = 0;
        apply_section_filter(mode);
        let count = mode.results.len();
        self.status = format!("{count} result(s)");
    }

    pub(crate) fn extension_running(&self) -> bool {
        matches!(
            self.local.mode.as_ref(),
            Some(FeatureMode::Extensions(mode)) if mode.is_running()
        )
    }

    /// True while a remote search is debouncing or a request is in flight.
    pub(crate) fn extension_remote_busy(&self) -> bool {
        matches!(
            self.local.mode.as_ref(),
            Some(FeatureMode::Extensions(mode))
                if mode.pending_remote.is_some() || mode.active_remote.is_some()
        )
    }

    /// Drains supervised-run events into the extension console and applies
    /// loader parsing when a Homebrew command exits successfully.
    pub(crate) fn poll_extension_run(&mut self) -> bool {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_ref() else {
            return false;
        };
        if mode.active_run.is_none()
            || self.local.last_extension_poll.elapsed() < Duration::from_millis(40)
        {
            return false;
        }
        self.local.last_extension_poll = Instant::now();
        let mut events = Vec::new();
        while let Some(event) = self.local.extension_runner.try_recv() {
            events.push(event);
        }
        if events.is_empty() {
            return false;
        }
        let mut status_update: Option<String> = None;
        let mut changed = false;
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            let label = mode
                .active_run
                .as_ref()
                .map(|run| run.label.clone())
                .unwrap_or_default();
            for event in events {
                changed = true;
                match event {
                    ScriptEvent::Started => {}
                    ScriptEvent::Stdout(line) => {
                        if mode.run_stdout.len() < MAX_RUN_STDOUT_LINES {
                            mode.run_stdout.push(line.clone());
                        }
                        mode.push_console(ExtensionConsoleKind::Stdout, line);
                    }
                    ScriptEvent::Stderr(line) => {
                        mode.push_console(ExtensionConsoleKind::Stderr, line);
                    }
                    ScriptEvent::Error(reason) => {
                        mode.push_console(ExtensionConsoleKind::Error, reason.clone());
                        status_update = Some(format!("{label}: {reason}"));
                    }
                    ScriptEvent::Truncated { dropped } => {
                        mode.push_console(
                            ExtensionConsoleKind::Error,
                            format!("{dropped} output line(s) were dropped or truncated"),
                        );
                    }
                    ScriptEvent::Exited { code } => {
                        mode.active_run = None;
                        let completion = mode.run_completion.take();
                        let program = mode.run_program.take();
                        let stdout = std::mem::take(&mut mode.run_stdout);
                        let parsed = if code == Some(0) {
                            completion.zip(program).and_then(|(outcome, program)| {
                                finalize_run_output(outcome, &program, &stdout)
                            })
                        } else {
                            None
                        };
                        if let Some((results, notice, status_line)) = parsed {
                            mode.all_results = results;
                            mode.section_filter = None;
                            mode.selected = 0;
                            apply_section_filter(mode);
                            mode.console.clear();
                            mode.notice = Some(notice);
                            status_update = Some(status_line);
                        } else {
                            let message = match code {
                                Some(0) => format!("{label} finished"),
                                Some(code) => format!("{label} exited with code {code}"),
                                None => format!("{label} finished without an exit code"),
                            };
                            mode.push_console(ExtensionConsoleKind::Info, message.clone());
                            mode.notice = Some(message.clone());
                            status_update = Some(message);
                        }
                    }
                    ScriptEvent::Killed => {
                        mode.active_run = None;
                        let message = format!("{label} cancelled");
                        mode.push_console(ExtensionConsoleKind::Info, message.clone());
                        status_update = Some(message);
                    }
                }
            }
        }
        if let Some(status) = status_update {
            self.status = status;
        }
        changed
    }

    // ----- Remote API requests ------------------------------------------

    fn spawn_remote_request(&self, id: u64, load: RemoteLoad) {
        let handle = self.handle.clone();
        let data_dir = self.data_dir.clone();
        std::thread::spawn(move || {
            let outcome = fetch_remote(&load, &data_dir);
            handle.update(move |launcher, _tx| {
                launcher.finish_remote_load(id, outcome);
            });
        });
    }

    /// Starts an explicit remote load immediately (Enter on a fetch row).
    fn begin_remote_load(&mut self, load: RemoteLoad) {
        let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() else {
            return;
        };
        if mode.extension_id() != Some(load.extension_id()) {
            return;
        }
        let id = mode.next_request();
        let label = load.label();
        mode.pending_remote = None;
        mode.active_remote = Some(ActiveRemote {
            id,
            label: label.clone(),
        });
        mode.notice = Some(format!("Loading {label}…"));
        self.status = format!("Loading {label}…");
        self.spawn_remote_request(id, load);
    }

    /// Fires a due debounced remote search. Results arrive via the app handle.
    pub(crate) fn poll_extension_remote(&mut self) -> bool {
        let pending = {
            let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() else {
                return false;
            };
            if mode.active_remote.is_some() {
                return false;
            }
            let now = Instant::now();
            let due = mode
                .pending_remote
                .as_ref()
                .is_some_and(|pending| now >= pending.due);
            if !due {
                return false;
            }
            let Some(pending) = mode.pending_remote.take() else {
                return false;
            };
            let label = pending.load.label();
            mode.active_remote = Some(ActiveRemote {
                id: pending.id,
                label: label.clone(),
            });
            mode.notice = Some(format!("Searching {label}…"));
            (pending.id, pending.load, label)
        };
        let (id, load, label) = pending;
        self.status = format!("Searching {label}…");
        self.spawn_remote_request(id, load);
        true
    }

    fn finish_remote_load(&mut self, id: u64, outcome: RemoteOutcome) {
        let status_update: Option<String> = {
            let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() else {
                return;
            };
            let Some(active) = mode.active_remote.as_ref() else {
                return;
            };
            if active.id != id {
                return;
            }
            mode.active_remote = None;
            if mode.pending_remote.is_some() {
                // The query changed while this request was in flight; the
                // newer debounced search will replace it.
                return;
            }
            match outcome {
                RemoteOutcome::Loaded {
                    load,
                    results,
                    notice,
                } => {
                    if mode.extension_id() != Some(load.extension_id()) {
                        return;
                    }
                    mode.all_results = results;
                    mode.section_filter = None;
                    mode.selected = 0;
                    apply_section_filter(mode);
                    let count = mode.row_count;
                    mode.notice = notice;
                    mode.console.clear();
                    Some(format!(
                        "{} · {count} result(s)",
                        if load.extension_id() == "github" {
                            "GitHub"
                        } else {
                            "Spotify"
                        }
                    ))
                }
                RemoteOutcome::Failed { message } => {
                    mode.notice = Some(message.clone());
                    Some(message)
                }
            }
        };
        if let Some(status) = status_update {
            self.status = status;
        }
    }

    // ----- Spotify OAuth login ---------------------------------------------

    pub(crate) fn dismiss_spotify_login_prompt(&mut self) {
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.login_prompt = false;
        }
        if let Err(error) = self.extensions.mark_spotify_login_prompted() {
            self.status = error;
        }
    }

    pub(crate) fn accept_spotify_login_prompt(&mut self) {
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.login_prompt = false;
        }
        if let Err(error) = self.extensions.mark_spotify_login_prompted() {
            self.status = error;
        }
        self.start_spotify_login();
    }

    fn start_spotify_login(&mut self) {
        if self.spotify_login.is_some() {
            self.status = "Spotify login is already in progress".to_owned();
            return;
        }
        let prepared = match prepare_spotify_login() {
            Ok(prepared) => prepared,
            Err(message) => {
                self.set_extension_notice(message);
                return;
            }
        };
        if let Err(error) = ansa_platform_api::open_url(prepared.authorize_url()) {
            self.set_extension_notice(format!("Could not open the Spotify login page: {error}"));
            return;
        }
        self.next_spotify_login = self.next_spotify_login.wrapping_add(1);
        let id = self.next_spotify_login;
        self.spotify_login = Some(id);
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.notice = Some(
                "Complete Spotify login in your browser. Waiting for the loopback callback…"
                    .to_owned(),
            );
            mode.login_pending = true;
        }
        self.status = "Opening Spotify login in your browser…".to_owned();
        let handle = self.handle.clone();
        let data_dir = self.data_dir.clone();
        std::thread::spawn(move || {
            let outcome = complete_spotify_login(&data_dir, prepared);
            handle.update(move |launcher, _tx| {
                launcher.finish_spotify_login(id, outcome);
            });
        });
    }

    fn set_extension_notice(&mut self, message: String) {
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.notice = Some(message.clone());
            mode.login_pending = false;
        }
        self.status = message;
    }

    fn finish_spotify_login(&mut self, id: u64, outcome: SpotifyLoginOutcome) {
        if self.spotify_login != Some(id) {
            return;
        }
        self.spotify_login = None;
        if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
            mode.login_pending = false;
        }
        match outcome {
            SpotifyLoginOutcome::Success { display_name } => {
                let _ = self.extensions.mark_spotify_login_prompted();
                self.extensions
                    .set_spotify_session(Some(display_name.clone()));
                let query = match self.local.mode.as_ref() {
                    Some(FeatureMode::Extensions(mode)) => mode.query.clone(),
                    _ => String::new(),
                };
                let on_detail = matches!(
                    self.local.mode.as_ref(),
                    Some(FeatureMode::Extensions(mode)) if !mode.is_manager()
                );
                if on_detail {
                    self.refresh_extension_mode(query);
                }
                self.set_extension_notice(format!(
                    "Signed in to Spotify as {display_name}. Type to search with your account."
                ));
            }
            SpotifyLoginOutcome::Failed { message } => self.set_extension_notice(message),
        }
    }

    fn logout_spotify(&mut self) {
        match spotify_logout(&self.data_dir) {
            Ok(()) => {
                self.extensions.set_spotify_session(None);
                let query = match self.local.mode.as_ref() {
                    Some(FeatureMode::Extensions(mode)) => mode.query.clone(),
                    _ => String::new(),
                };
                let on_detail = matches!(
                    self.local.mode.as_ref(),
                    Some(FeatureMode::Extensions(mode)) if !mode.is_manager()
                );
                if on_detail {
                    self.refresh_extension_mode(query);
                }
                self.set_extension_notice(
                    "Logged out of Spotify. The stored login was removed.".to_owned(),
                );
            }
            Err(message) => self.set_extension_notice(message),
        }
    }

    // ----- Result execution ---------------------------------------------

    fn execute_extension_result(&mut self, result: ExtensionResult) {
        let target = result.target.clone();
        self.execute_extension_action(result.action, &target);
    }

    /// Runs a secondary action from the Actions popup by index.
    pub(crate) fn execute_extension_secondary(&mut self, index: usize) {
        let selected = match self.local.mode.as_ref() {
            Some(FeatureMode::Extensions(mode)) if !mode.is_running() => {
                mode.selected_result().and_then(|result| {
                    result
                        .secondary_actions
                        .get(index)
                        .map(|secondary| (secondary.action.clone(), result.target.clone()))
                })
            }
            _ => None,
        };
        if let Some((action, target)) = selected {
            self.execute_extension_action(action, &target);
        }
    }

    fn execute_extension_action(&mut self, action: ExtensionAction, target: &str) {
        match action {
            ExtensionAction::Copy { text } => match self.copy_text(&text) {
                Ok(()) => self.status = format!("Copied {}", truncate_label(&text)),
                Err(error) => self.status = format!("Copy failed: {error}"),
            },
            ExtensionAction::OpenUrl { url } => match ansa_platform_api::open_url(&url) {
                Ok(()) => {
                    self.status = format!("Opened {}", truncate_label(target));
                    self.dismiss(true);
                }
                Err(error) => self.status = format!("Could not open link: {error}"),
            },
            ExtensionAction::OpenUri { uri } => {
                match ansa_platform_api::open_uri(&uri, &["spotify"]) {
                    Ok(()) => {
                        self.status = format!("Opened {}", truncate_label(target));
                        self.dismiss(true);
                    }
                    Err(error) => {
                        self.status =
                            format!("Could not open app link: {error} · try the web player result");
                    }
                }
            }
            ExtensionAction::Run {
                program,
                args,
                label,
                outcome,
            } => {
                if self.extension_running() {
                    self.status = "A Homebrew command is already running".to_owned();
                    return;
                }
                let label = if label.trim().is_empty() {
                    truncate_label(target)
                } else {
                    truncate_label(&label)
                };
                if let Err(error) = self.start_extension_run(label.clone(), program, args, outcome)
                {
                    let message = format!("Could not start {label}: {error}");
                    if let Some(FeatureMode::Extensions(mode)) = self.local.mode.as_mut() {
                        mode.push_console(ExtensionConsoleKind::Error, message.clone());
                    }
                    self.status = message;
                }
            }
            ExtensionAction::Remote { load } => self.begin_remote_load(load),
            ExtensionAction::SaveColor { hex, name } => {
                match self.extensions.toggle_saved_color(&hex, &name) {
                    Ok(saved) => {
                        let query = match self.local.mode.as_ref() {
                            Some(FeatureMode::Extensions(mode)) => mode.query.clone(),
                            _ => String::new(),
                        };
                        self.refresh_extension_mode(query);
                        self.status = format!(
                            "{} {hex}",
                            if saved {
                                "Saved color"
                            } else {
                                "Removed color"
                            }
                        );
                    }
                    Err(error) => self.status = error,
                }
            }
            ExtensionAction::Media { command } => {
                match ansa_platform_api::media_control(command.wire()) {
                    Ok(()) => self.status = format!("Media: {}", command.label()),
                    Err(error) => self.status = format!("Media control: {error}"),
                }
            }
            ExtensionAction::SpotifyLogin => self.start_spotify_login(),
            ExtensionAction::SpotifyLogout => self.logout_spotify(),
        }
    }
}

fn truncate_label(value: &str) -> String {
    ansa_extensions::truncate_chars(value, 96)
}
