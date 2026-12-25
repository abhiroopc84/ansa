//! Declarative extension host for ansa.
//!
//! # Trust model
//!
//! Extensions are **data, not code**. User-installed extensions are JSON
//! manifests that can only open an HTTPS URL or copy text to the clipboard.
//! They cannot spawn processes, read files, make network requests, or access
//! launcher storage. Official extensions are self-contained packages installed
//! from `useansa/extensions`; their metadata selects one of four reviewed host
//! runtimes (Color Picker, GitHub, Spotify, Homebrew). Color Picker, GitHub and
//! Spotify are formatting plus URL/API handoff, and Homebrew builds argv vectors
//! for the locally installed `brew` binary, which the launcher runs through its
//! supervised process runner without a shell.
//!
//! Official packages are not preinstalled: the Extensions manager browses and
//! installs them on demand. User-installed manifests are loaded disabled until
//! the user enables them from the Extensions surface, where every capability is
//! shown before consent.

#![forbid(unsafe_code)]

mod brew_discovery;
mod catalog;
mod manifest;
mod plugin;
mod spotify_auth;
mod templates;

use std::collections::BTreeMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use ansa_domain::{Command, CommandId, CommandKind};
use plugin::parse_plugin_output;
use serde::{Deserialize, Serialize};

pub use brew_discovery::discover_brew;
pub use catalog::{
    CATALOG_DIR, CatalogEntry, CatalogPackage, CatalogWasm, EXTENSION_CATALOG_URL,
    EXTENSION_CATALOG_URL_ENV, ExtensionCatalog, ExtensionRuntime, MAX_CATALOG_BYTES,
    MAX_CATALOG_ENTRIES, MAX_CATALOG_PACKAGE_BYTES, catalog_base_url, catalog_package_path,
    catalog_package_url, catalog_wasm_path, catalog_wasm_url, extension_catalog_url,
    parse_catalog_package, parse_extension_catalog,
};
pub use manifest::{
    CommandSummary, ExtensionManifest, ExtensionPermission, MAX_AUTHOR_CHARS, MAX_COMMANDS,
    MAX_COPY_TEMPLATE_CHARS, MAX_DESCRIPTION_CHARS, MAX_ICON_CHARS, MAX_ID_CHARS, MAX_KEYWORDS,
    MAX_NAME_CHARS, MAX_SUBTITLE_CHARS, MAX_TITLE_CHARS, MAX_URL_TEMPLATE_CHARS, MAX_VERSION_CHARS,
    ManifestAction, ManifestCommand, RESERVED_IDS,
};
pub use plugin::{
    MAX_PLUGIN_FUEL, MAX_PLUGIN_INPUT_BYTES, MAX_PLUGIN_MEMORY_BYTES, MAX_PLUGIN_OUTPUT_BYTES,
    MAX_PLUGIN_WASM_BYTES, PluginAuth, PluginRemoteRequest, PluginRuntime, sha256_hex,
    validate_wasm_bytes, verify_wasm_bytes,
};
pub use spotify_auth::{
    DEFAULT_SPOTIFY_REDIRECT_URI, SPOTIFY_LOGIN_SCOPES, SpotifyAuthTokens,
    credentials_available as spotify_credentials_available,
    login_client_id as spotify_login_client_id, login_configured as spotify_login_configured,
    login_redirect_uri as spotify_login_redirect_uri, parse_spotify_auth_tokens,
    parse_spotify_profile, parse_spotify_token, spotify_authorize_url,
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

/// Implementation family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionKind {
    /// WebAssembly plugin installed from the official catalog.
    Wasm,
    /// User-supplied declarative JSON manifest.
    Declarative,
}

/// Branding available for official extension commands in launcher search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionLogo {
    Spotify,
    Brew,
    ColorPicker,
    GitHub,
}

impl ExtensionLogo {
    /// Looks up the bundled logo for an official catalog entry, even before installation.
    pub fn for_catalog_id(id: &str) -> Option<Self> {
        match id {
            "spotify" => Some(Self::Spotify),
            "brew" => Some(Self::Brew),
            "color" => Some(Self::ColorPicker),
            "github" => Some(Self::GitHub),
            _ => None,
        }
    }
}

/// Where an extension came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExtensionSource {
    /// Installed from the official `useansa/extensions` catalog.
    Catalog(PathBuf),
    /// User-supplied declarative JSON manifest in `<data_dir>/extensions`.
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
    pub(crate) plugin_path: Option<PathBuf>,
    pub(crate) plugin_sha256: Option<String>,
    pub(crate) allowed_hosts: Vec<String>,
    manifest: Option<ExtensionManifest>,
}

impl InstalledExtension {
    /// True for an official package installed from the catalog. The runtime
    /// behavior is reviewed first-party host code, while metadata comes from
    /// the installed package.
    pub fn is_builtin(&self) -> bool {
        matches!(self.source, ExtensionSource::Catalog(_))
    }

    pub fn is_wasm_plugin(&self) -> bool {
        self.kind == ExtensionKind::Wasm
    }

    /// True for an official catalog extension.
    pub fn is_official(&self) -> bool {
        self.is_builtin()
    }

    /// Returns the bundled logo if this extension was installed from the official catalog.
    pub fn logo(&self) -> Option<ExtensionLogo> {
        if !self.is_official() {
            return None;
        }
        ExtensionLogo::for_catalog_id(&self.id)
    }

    pub fn is_user_installed(&self) -> bool {
        matches!(self.source, ExtensionSource::User(_))
    }

    pub fn manifest_path(&self) -> Option<&Path> {
        match &self.source {
            ExtensionSource::Catalog(path) | ExtensionSource::User(path) => Some(path),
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

/// Remote host-mediated HTTP request produced by a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteLoad {
    Plugin(PluginRemoteRequest),
}

impl RemoteLoad {
    pub fn label(&self) -> String {
        match self {
            Self::Plugin(request) => request.label(),
        }
    }

    /// Extension that owns this request.
    pub fn extension_id(&self) -> &str {
        match self {
            Self::Plugin(request) => &request.extension_id,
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
    /// Optional host-mediated remote request to run asynchronously.
    pub remote: Option<RemoteLoad>,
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
    plugins: PluginRuntime,
    /// Non-secret display label for an active Spotify OAuth session, or None
    /// when logged out. Tokens live in the OS credential vault owned by the
    /// shell, never in this host state.
    spotify_session: Option<String>,
}

impl ExtensionHost {
    /// Loads installed catalog packages from `<data_dir>/extensions/catalog`,
    /// user manifests from `<data_dir>/extensions` and the persisted enabled
    /// state. Invalid packages/manifests are reported through
    /// [`ExtensionHost::warnings`] and never prevent the launcher from starting.
    pub fn load(data_dir: impl AsRef<Path>) -> Self {
        let data_dir = data_dir.as_ref().to_path_buf();
        let extensions_dir = data_dir.join(EXTENSIONS_DIR);
        let mut warnings = Vec::new();
        let state = load_state(&extensions_dir, &mut warnings);
        let mut extensions = Vec::new();
        let mut triggers: BTreeMap<String, String> = BTreeMap::new();
        load_catalog_extensions(
            &extensions_dir,
            &mut extensions,
            &mut triggers,
            &mut warnings,
        );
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
            brew_path: brew_discovery::discover_brew(),
            plugins: PluginRuntime::new(),
            spotify_session: None,
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// All installed extensions in display order: installed catalog packages,
    /// then user manifests ordered by file name.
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

    /// Returns the logo for an enabled official extension's root-search command.
    pub fn command_logo(&self, command_id: &CommandId) -> Option<ExtensionLogo> {
        if command_id.namespace() != EXTENSION_NAMESPACE {
            return None;
        }
        let extension = self.extension(command_id.local())?;
        if !extension.enabled {
            return None;
        }
        extension.logo()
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

    /// Installs or updates one validated official package from
    /// `useansa/extensions`. The JSON and WebAssembly bytes are re-validated
    /// (including the SHA-256 pin) before writing under
    /// `<data_dir>/extensions/catalog/<id>.json` and `<id>.wasm`.
    pub fn install_catalog_package(
        &mut self,
        raw_json: &str,
        wasm_bytes: &[u8],
    ) -> Result<CatalogPackage, String> {
        let package = parse_catalog_package(raw_json)?;
        verify_wasm_bytes(wasm_bytes, &package.wasm.sha256)?;
        validate_wasm_bytes(wasm_bytes)?;
        if self
            .extensions
            .iter()
            .any(|extension| extension.id == package.id && !extension.is_official())
        {
            return Err(format!(
                "A user manifest already uses the id “{}”. Rename or remove it before installing the official extension.",
                package.id
            ));
        }
        let path = catalog_package_path(&self.data_dir, &package.id)?;
        let wasm_path = catalog_wasm_path(&self.data_dir, &package.id)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                format!("Could not create the extension catalog directory: {error}")
            })?;
        }
        fs::write(&wasm_path, wasm_bytes)
            .map_err(|error| format!("Could not save the plugin binary: {error}"))?;
        if let Err(error) = fs::write(&path, raw_json) {
            let _ = fs::remove_file(&wasm_path);
            return Err(format!("Could not save the extension package: {error}"));
        }
        self.reload();
        let loaded = self
            .extension(&package.id)
            .is_some_and(|extension| extension.is_official() && extension.is_wasm_plugin());
        if !loaded {
            let _ = fs::remove_file(&path);
            let _ = fs::remove_file(&wasm_path);
            self.reload();
            return Err(format!(
                "The package “{}” could not be loaded after installation: {}",
                package.id,
                self.warnings.join(" · ")
            ));
        }
        if self
            .extension(&package.id)
            .is_some_and(|extension| !extension.enabled)
        {
            self.set_enabled(&package.id, true)?;
        }
        Ok(package)
    }

    /// Removes an installed official package from the profile. User manifests
    /// are never deleted by ansa.
    pub fn uninstall_catalog_package(&mut self, id: &str) -> Result<(), String> {
        let Some(extension) = self.extension(id) else {
            return Err(format!("Extension “{id}” is not installed."));
        };
        if !extension.is_official() {
            return Err(
                "Only official catalog extensions can be removed here. User manifests are files you manage yourself."
                    .to_owned(),
            );
        }
        let path = catalog_package_path(&self.data_dir, id)?;
        for target in [path, catalog_wasm_path(&self.data_dir, id)?] {
            match fs::remove_file(&target) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(format!("Could not remove the extension package: {error}"));
                }
            }
        }
        self.reload();
        let previous = self.state.enabled.remove(id);
        if let Err(error) = self.save_state() {
            if let Some(value) = previous {
                self.state.enabled.insert(id.to_owned(), value);
            }
            return Err(error);
        }
        Ok(())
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
            ExtensionKind::Wasm => {
                let request = serde_json::json!({
                    "operation": "query",
                    "extension_id": extension.id,
                    "query": query,
                    "context": self.plugin_context(),
                })
                .to_string();
                let raw = self.call_plugin(extension, &request)?;
                let output =
                    parse_plugin_output(&raw, extension, query, self.brew_path.as_deref())?;
                if let Some(RemoteLoad::Plugin(remote)) = &output.remote
                    && remote.extension_id != extension.id
                {
                    return Err(
                        "plugin returned a remote request for another extension.".to_owned()
                    );
                }
                output
            }
            ExtensionKind::Declarative => query_declarative(extension, query),
        };
        Ok(bound_output(output))
    }

    fn plugin_context(&self) -> serde_json::Value {
        let saved_colors: Vec<serde_json::Value> = self
            .state
            .saved_colors
            .iter()
            .map(|color| {
                serde_json::json!({
                    "hex": color.hex,
                    "name": color.name,
                })
            })
            .collect();
        serde_json::json!({
            "account": self.spotify_session,
            "spotify_logged_in": self.spotify_session.is_some(),
            "saved_colors": saved_colors,
            "spotify_login_configured": spotify_auth::login_configured(),
            "spotify_redirect_uri": spotify_auth::login_redirect_uri(),
            "spotify_credentials_available": spotify_auth::credentials_available(),
            "brew_available": self.brew_path.is_some(),
            "platform": std::env::consts::OS,
        })
    }

    fn call_plugin(
        &self,
        extension: &InstalledExtension,
        request_json: &str,
    ) -> Result<String, String> {
        let path = extension
            .plugin_path
            .as_ref()
            .ok_or_else(|| "extension has no plugin binary.".to_owned())?;
        let sha256 = extension
            .plugin_sha256
            .as_ref()
            .ok_or_else(|| "extension has no plugin digest.".to_owned())?;
        let bytes = fs::read(path)
            .map_err(|error| format!("could not read the extension plugin: {error}"))?;
        verify_wasm_bytes(&bytes, sha256)?;
        let key = format!("{}:{sha256}", extension.id);
        self.plugins
            .call(&key, &bytes, request_json)
            .map_err(|error| format!("{} plugin failed: {error}", extension.name))
    }

    /// Runs an installed WebAssembly plugin operation (remote parse, Homebrew
    /// output parse, etc.) and validates its response with the same permission
    /// checks used for queries.
    pub fn run_plugin_operation(
        &self,
        extension_id: &str,
        request_json: &str,
    ) -> Result<ExtensionOutput, String> {
        let extension = self
            .extension(extension_id)
            .ok_or_else(|| format!("Extension “{extension_id}” was not found."))?;
        if extension.kind != ExtensionKind::Wasm {
            return Err(format!(
                "Extension “{extension_id}” is not a WebAssembly plugin."
            ));
        }
        if !extension.enabled {
            return Err(format!(
                "{} is disabled. Enable it from Extensions first.",
                extension.name
            ));
        }
        let raw = self.call_plugin(extension, request_json)?;
        let current_query = serde_json::from_str::<serde_json::Value>(request_json)
            .ok()
            .and_then(|value| {
                value
                    .get("query")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let output = plugin::parse_plugin_output(
            &raw,
            extension,
            &current_query,
            self.brew_path.as_deref(),
        )?;
        Ok(bound_output(output))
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
                .with_subtitle(if total == 0 {
                    "Browse and install official extensions from useansa/extensions".to_owned()
                } else {
                    format!(
                        "{enabled} of {total} installed extensions enabled · Browse official catalog or manifests"
                    )
                })
                .with_keywords([
                    "extensions",
                    "extension",
                    "ext",
                    "plugins",
                    "manifests",
                    "store",
                    "browse",
                    "install",
                ]),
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

/// Runs a plugin operation for a worker thread by loading the installed
/// profile from disk (used by remote response parsing).
pub fn run_plugin_operation(
    data_dir: impl AsRef<Path>,
    extension_id: &str,
    request_json: &str,
) -> Result<ExtensionOutput, String> {
    let host = ExtensionHost::load(data_dir);
    host.run_plugin_operation(extension_id, request_json)
}

/// Bounds and sanitizes extension output before it reaches the renderer.
fn bound_output(mut output: ExtensionOutput) -> ExtensionOutput {
    output.results.truncate(64);
    if let Some(notice) = &mut output.notice {
        *notice = truncate_chars(notice, 512);
    }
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
            remote: None,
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
    ExtensionOutput {
        results,
        notice,
        remote: None,
    }
}

fn load_catalog_extensions(
    extensions_dir: &Path,
    extensions: &mut Vec<InstalledExtension>,
    triggers: &mut BTreeMap<String, String>,
    warnings: &mut Vec<String>,
) {
    let catalog_dir = extensions_dir.join(CATALOG_DIR);
    let entries = match fs::read_dir(&catalog_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            warnings.push(format!(
                "Could not read the installed extension catalog directory: {error}"
            ));
            return;
        }
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.')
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
    if files.len() > MAX_CATALOG_ENTRIES {
        warnings.push(format!(
            "Only the first {MAX_CATALOG_ENTRIES} installed catalog packages were loaded; {} extra file(s) were ignored.",
            files.len() - MAX_CATALOG_ENTRIES
        ));
        files.truncate(MAX_CATALOG_ENTRIES);
    }
    for (name, path) in files {
        let package = match read_catalog_package_file(&path) {
            Ok(package) => package,
            Err(error) => {
                warnings.push(format!("{name}: {error}"));
                continue;
            }
        };
        if name != format!("{}.json", package.id) {
            warnings.push(format!(
                "{name}: package id “{}” does not match the file name; this package was skipped.",
                package.id
            ));
            continue;
        }
        if extensions
            .iter()
            .any(|extension| extension.id == package.id)
        {
            warnings.push(format!(
                "{name}: id “{}” is already installed; this package was skipped.",
                package.id
            ));
            continue;
        }
        if triggers.contains_key(&package.id) {
            warnings.push(format!(
                "{name}: trigger “{}” is already in use by another extension; this package was skipped.",
                package.id
            ));
            continue;
        }
        let wasm_path = catalog_dir.join(format!("{}.wasm", package.id));
        let wasm_bytes = match read_catalog_wasm_file(&wasm_path) {
            Ok(bytes) => bytes,
            Err(error) => {
                warnings.push(format!("{name}: {error}"));
                continue;
            }
        };
        if let Err(error) = verify_wasm_bytes(&wasm_bytes, &package.wasm.sha256) {
            warnings.push(format!("{name}: {error}"));
            continue;
        }
        let mut keywords = package.keywords;
        keywords.retain(|keyword| {
            if let Some(owner) = triggers.get(keyword) {
                warnings.push(format!(
                    "{name}: keyword “{keyword}” is already used by {owner} and was ignored."
                ));
                false
            } else {
                true
            }
        });
        triggers.insert(package.id.clone(), package.id.clone());
        for keyword in &keywords {
            triggers.insert(keyword.clone(), package.id.clone());
        }
        extensions.push(InstalledExtension {
            id: package.id.clone(),
            name: package.name.clone(),
            version: package.version.clone(),
            description: package.description.clone(),
            author: package.author.clone(),
            icon: package.icon.clone(),
            keywords,
            placeholder: package.placeholder,
            kind: package.runtime.kind(),
            source: ExtensionSource::Catalog(path),
            enabled: true,
            permissions: package.permissions,
            commands: package.commands,
            plugin_path: Some(wasm_path),
            plugin_sha256: Some(package.wasm.sha256),
            allowed_hosts: package.allowed_hosts,
            manifest: None,
        });
    }
}

fn read_catalog_wasm_file(path: &Path) -> Result<Vec<u8>, String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("could not inspect plugin binary: {error}"))?;
    if metadata.len() > MAX_PLUGIN_WASM_BYTES as u64 {
        return Err(format!(
            "plugin binary is larger than {MAX_PLUGIN_WASM_BYTES} bytes and was skipped"
        ));
    }
    fs::read(path).map_err(|error| format!("could not read plugin binary: {error}"))
}

fn read_catalog_package_file(path: &Path) -> Result<CatalogPackage, String> {
    let metadata =
        fs::metadata(path).map_err(|error| format!("could not inspect package: {error}"))?;
    if metadata.len() > MAX_CATALOG_PACKAGE_BYTES as u64 {
        return Err(format!(
            "package is larger than {MAX_CATALOG_PACKAGE_BYTES} bytes and was skipped"
        ));
    }
    let mut file =
        fs::File::open(path).map_err(|error| format!("could not open package: {error}"))?;
    let mut content = String::new();
    file.by_ref()
        .take(MAX_CATALOG_PACKAGE_BYTES as u64 + 1)
        .read_to_string(&mut content)
        .map_err(|error| format!("package is not valid UTF-8: {error}"))?;
    if content.len() > MAX_CATALOG_PACKAGE_BYTES {
        return Err(format!(
            "package is larger than {MAX_CATALOG_PACKAGE_BYTES} bytes and was skipped"
        ));
    }
    parse_catalog_package(&content)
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
                    plugin_path: None,
                    plugin_sha256: None,
                    allowed_hosts: Vec::new(),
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

    #[allow(clippy::too_many_arguments)]
    const SMOKE_WASM: &[u8] = include_bytes!("../tests/fixtures/smoke.wasm");

    #[allow(clippy::too_many_arguments)]
    fn package_json(
        id: &str,
        name: &str,
        description: &str,
        icon: &str,
        keywords: &str,
        placeholder: &str,
        permissions: &str,
        allowed_hosts: &str,
        command: &str,
    ) -> String {
        let sha256 = sha256_hex(SMOKE_WASM);
        format!(
            r#"{{
                "schema_version": 1,
                "id": "{id}",
                "name": "{name}",
                "version": "2.0.0",
                "description": "{description}",
                "author": "ansa",
                "icon": "{icon}",
                "keywords": [{keywords}],
                "placeholder": "{placeholder}",
                "runtime": "wasm",
                "wasm": {{ "entry": "smoke.wasm", "sha256": "{sha256}" }},
                "permissions": [{permissions}],
                "allowed_hosts": [{allowed_hosts}],
                "commands": [{{ "title": "{command}", "subtitle": "Test command" }}]
            }}"#
        )
    }

    fn fixture_package(id: &str) -> String {
        match id {
            "color" => package_json(
                "color",
                "Color Picker",
                "Convert, name and save colors.",
                "palette",
                r#""color", "colour", "colors", "hex", "palette""#,
                "Enter a color",
                r#""clipboard", "state""#,
                "",
                "Convert colors",
            ),
            "spotify" => package_json(
                "spotify",
                "Spotify",
                "Control playback and search Spotify.",
                "play",
                r#""spotify""#,
                "Search Spotify",
                r#""open_links", "open_app_links", "network", "media_controls", "spotify_account""#,
                r#""api.spotify.com""#,
                "Playback controls",
            ),
            "github" => package_json(
                "github",
                "GitHub",
                "Search repositories and issues.",
                "code",
                r#""github", "gh""#,
                "Search repositories",
                r#""open_links", "network""#,
                r#""api.github.com""#,
                "Search",
            ),
            "brew" => package_json(
                "brew",
                "Homebrew",
                "Search and manage Homebrew packages.",
                "terminal",
                r#""brew", "homebrew""#,
                "Search formulae",
                r#""open_links", "run_local_commands""#,
                "",
                "Search",
            ),
            other => panic!("unknown fixture package {other}"),
        }
    }

    fn install_fixtures(host: &mut ExtensionHost, ids: &[&str]) {
        for id in ids {
            host.install_catalog_package(&fixture_package(id), SMOKE_WASM)
                .unwrap();
        }
    }

    fn host_with_fixtures(ids: &[&str]) -> (tempfile::TempDir, ExtensionHost) {
        let dir = tempfile::tempdir().unwrap();
        let mut host = ExtensionHost::load(dir.path());
        install_fixtures(&mut host, ids);
        (dir, host)
    }

    #[test]
    fn catalog_extensions_are_absent_until_installed() {
        let dir = tempfile::tempdir().unwrap();
        let host = ExtensionHost::load(dir.path());
        assert!(host.extensions().is_empty());
        assert!(host.warnings().is_empty());
        assert!(host.trigger("color").is_none());
        assert!(host.query("color", "ff6600").is_err());
        let commands = host.commands();
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].id.as_str(), EXTENSION_MANAGE_COMMAND_ID);
        assert_eq!(
            ExtensionLogo::for_catalog_id("spotify"),
            Some(ExtensionLogo::Spotify)
        );
        assert_eq!(
            host.command_logo(&CommandId::parse("extension:spotify").unwrap()),
            None
        );
    }

    #[test]
    fn installed_catalog_packages_are_enabled_and_query_surfaces() {
        let (_dir, host) = host_with_fixtures(&["color", "spotify", "github", "brew"]);
        let mut ids: Vec<&str> = host
            .extensions()
            .iter()
            .map(|ext| ext.id.as_str())
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, ["brew", "color", "github", "spotify"]);
        assert!(host.warnings().is_empty(), "{:?}", host.warnings());
        assert!(
            host.extensions()
                .iter()
                .all(|ext| ext.enabled && ext.is_official())
        );
        let commands = host.commands();
        assert_eq!(commands[0].id.as_str(), EXTENSION_MANAGE_COMMAND_ID);
        assert_eq!(commands.len(), 5);
        assert!(commands.iter().all(|command| matches!(
            &command.kind,
            CommandKind::Feature { namespace } if namespace == EXTENSION_NAMESPACE
        )));
        for command in &commands {
            let expected = match command.id.as_str() {
                "extension:manage" => None,
                "extension:color" => Some(ExtensionLogo::ColorPicker),
                "extension:spotify" => Some(ExtensionLogo::Spotify),
                "extension:github" => Some(ExtensionLogo::GitHub),
                "extension:brew" => Some(ExtensionLogo::Brew),
                other => panic!("unexpected command {other}"),
            };
            assert_eq!(host.command_logo(&command.id), expected);
        }
        assert_eq!(
            host.command_logo(&CommandId::parse("app:spotify").unwrap()),
            None
        );
        assert!(host.trigger("Colour").is_some_and(|ext| ext.id == "color"));
        assert!(host.trigger("gh").is_some_and(|ext| ext.id == "github"));
        assert!(host.trigger("brew").is_some_and(|ext| ext.id == "brew"));

        let color = host.query("color", "ff6600").unwrap();
        assert_eq!(color.results[0].title, "#FF6600");
        assert_eq!(
            color.results[0].action,
            ExtensionAction::Copy {
                text: "#FF6600".to_owned()
            }
        );
        let spotify = host.query("spotify", "").unwrap();
        assert_eq!(spotify.results[0].action, ExtensionAction::SpotifyLogin);
        assert!(host.query("missing", "").is_err());
        assert!(host.query("brew", "").is_ok());
    }

    #[test]
    fn catalog_install_and_uninstall_update_profile_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut host = ExtensionHost::load(dir.path());
        let package = host
            .install_catalog_package(&fixture_package("color"), SMOKE_WASM)
            .unwrap();
        assert_eq!(package.id, "color");
        assert!(host.trigger("color").is_some());
        let installed = host.extension("color").unwrap();
        assert!(installed.is_official());
        assert!(installed.manifest_path().is_some_and(|path| path.is_file()));
        host.uninstall_catalog_package("color").unwrap();
        assert!(host.extensions().is_empty());
        assert!(host.trigger("color").is_none());

        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        fs::write(ext_dir.join("wikipedia.json"), WIKI).unwrap();
        let mut host = ExtensionHost::load(dir.path());
        assert!(host.uninstall_catalog_package("wikipedia").is_err());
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
    fn plugin_actions_must_match_declared_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let mut host = ExtensionHost::load(dir.path());
        let raw = fixture_package("color").replace(
            r#""permissions": ["clipboard", "state"]"#,
            r#""permissions": ["clipboard"]"#,
        );
        host.install_catalog_package(&raw, SMOKE_WASM).unwrap();
        let error = host.query("color", "ff6600").unwrap_err();
        assert!(
            error.contains("permission") && error.contains("Save extension state"),
            "{error}"
        );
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
        assert_eq!(host.commands().len(), 1);

        host.set_enabled("wikipedia", true).unwrap();
        assert!(
            host.trigger("wiki")
                .is_some_and(|ext| ext.id == "wikipedia")
        );
        assert_eq!(host.commands().len(), 2);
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
    fn user_manifest_with_an_official_id_does_not_get_its_logo() {
        let dir = tempfile::tempdir().unwrap();
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
        fs::create_dir_all(&ext_dir).unwrap();
        let manifest = WIKI.replace(r#""id": "wikipedia""#, r#""id": "spotify""#);
        fs::write(ext_dir.join("spotify.json"), manifest).unwrap();

        let mut host = ExtensionHost::load(dir.path());
        host.set_enabled("spotify", true).unwrap();
        let command = CommandId::parse("extension:spotify").unwrap();
        assert!(host.commands().iter().any(|row| row.id == command));
        assert_eq!(host.command_logo(&command), None);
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
        assert_eq!(host.extensions().len(), 1);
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
        let mut host = ExtensionHost::load(dir.path());
        host.reload();
        install_fixtures(&mut host, &["color"]);
        let wiki = host.extension("wikipedia").unwrap();
        assert_eq!(wiki.keywords, ["wiki"]);
        assert!(
            host.warnings()
                .iter()
                .any(|warning| warning.contains("“color”")),
            "{:?}",
            host.warnings()
        );
        assert!(host.trigger("color").is_some_and(|ext| ext.id == "color"));
    }

    #[test]
    fn disabling_installed_catalog_extensions_hides_commands_and_triggers() {
        let (dir, mut host) = host_with_fixtures(&["color", "spotify", "github", "brew"]);
        host.set_enabled("nope", true).unwrap_err();
        host.set_enabled("color", false).unwrap();
        assert!(host.trigger("color").is_none());
        assert!(host.query("color", "ff0000").is_err());
        assert_eq!(host.commands().len(), 4);
        assert_eq!(
            host.extension("color").and_then(InstalledExtension::logo),
            Some(ExtensionLogo::ColorPicker)
        );
        assert_eq!(
            host.command_logo(&CommandId::parse("extension:color").unwrap()),
            None
        );
        assert_eq!(host.filter("color")[0].id, "color");
        assert_eq!(host.filter("").len(), 4);
        assert!(host.filter("zzzz").is_empty());
        let reloaded = ExtensionHost::load(dir.path());
        assert!(!reloaded.extension("color").unwrap().enabled);
    }

    #[test]
    fn corrupt_state_falls_back_to_defaults() {
        let (dir, _host) = host_with_fixtures(&["color"]);
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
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
        assert_eq!(host.extensions().len(), 0);
        assert_eq!(host.warnings().len(), 1);
        assert!(host.warnings()[0].contains("larger than"));
    }

    #[test]
    fn saved_colors_toggle_appear_in_color_query_and_persist() {
        let (dir, mut host) = host_with_fixtures(&["color"]);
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
        let (dir, _host) = host_with_fixtures(&["color"]);
        let ext_dir = dir.path().join(EXTENSIONS_DIR);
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
            remote: None,
        });
        assert_eq!(output.results.len(), 64);
        assert!(output.results[0].title.chars().count() <= 96);
        assert!(output.results[0].detail.chars().count() <= 1024);
        assert!(output.results[0].target.chars().count() <= 2048);
        assert_eq!(output.results[0].badge, "toolongb");
    }
}
