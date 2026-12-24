//! Sandboxed WebAssembly plugin runtime for installed extensions.
//!
//! Plugins are pure computations compiled to `wasm32-unknown-unknown`. They
//! have **no imports**: no filesystem, process, network, clock or host calls.
//! The host passes one JSON request in linear memory and reads one bounded JSON
//! response. Every action in that response is validated against the package's
//! declared permissions and allowed hosts before it reaches the UI or the
//! operating system. Execution is bounded by fuel and a linear-memory limit.

use std::collections::HashMap;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use wasmi::{Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder};

use crate::manifest::ExtensionPermission;
use crate::templates::{is_single_line_clean, is_spotify_uri, is_valid_https_url, truncate_chars};
use crate::{
    ExtensionAction, ExtensionOutput, ExtensionResult, ExtensionSecondaryAction,
    InstalledExtension, MediaCommand, RemoteLoad, RunOutcome,
};

/// Maximum accepted plugin binary size.
pub const MAX_PLUGIN_WASM_BYTES: usize = 4 * 1024 * 1024;
/// Maximum JSON request passed into a plugin.
pub const MAX_PLUGIN_INPUT_BYTES: usize = 128 * 1024;
/// Maximum JSON response read from a plugin.
pub const MAX_PLUGIN_OUTPUT_BYTES: usize = 512 * 1024;
/// Maximum linear memory a plugin may allocate.
pub const MAX_PLUGIN_MEMORY_BYTES: usize = 32 * 1024 * 1024;
/// Maximum wasmi fuel per plugin call.
pub const MAX_PLUGIN_FUEL: u64 = 25_000_000;

fn default_remote_kind() -> String {
    "query".to_owned()
}

/// Authentication capability used by a host-mediated remote request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginAuth {
    None,
    GithubToken,
    SpotifyToken,
}

impl PluginAuth {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "none" | "" => Ok(Self::None),
            "github_token" => Ok(Self::GithubToken),
            "spotify_token" => Ok(Self::SpotifyToken),
            other => Err(format!(
                "plugin requested unknown network auth “{}”",
                truncate_chars(other, 32)
            )),
        }
    }
}

/// A validated host-mediated HTTP GET request produced by a plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRemoteRequest {
    pub extension_id: String,
    pub query: String,
    pub kind: String,
    pub label: String,
    pub url: String,
    pub auth: PluginAuth,
    pub accept: Option<String>,
}

impl PluginRemoteRequest {
    pub fn label(&self) -> String {
        self.label.clone()
    }
}

/// Cache of compiled plugin modules, keyed by extension id + SHA-256.
pub struct PluginRuntime {
    engine: Engine,
    modules: Mutex<HashMap<String, Arc<Module>>>,
}

impl fmt::Debug for PluginRuntime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PluginRuntime").finish_non_exhaustive()
    }
}

impl Default for PluginRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl PluginRuntime {
    pub fn new() -> Self {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        Self {
            engine,
            modules: Mutex::new(HashMap::new()),
        }
    }

    fn compile(&self, key: &str, bytes: &[u8]) -> Result<Arc<Module>, String> {
        if bytes.len() > MAX_PLUGIN_WASM_BYTES {
            return Err(format!(
                "plugin binary is larger than {MAX_PLUGIN_WASM_BYTES} bytes."
            ));
        }
        if let Ok(cache) = self.modules.lock()
            && let Some(module) = cache.get(key)
        {
            return Ok(Arc::clone(module));
        }
        let module = Module::new(&self.engine, bytes)
            .map_err(|error| format!("plugin is not a valid WebAssembly module: {error}"))?;
        let module = Arc::new(module);
        if let Ok(mut cache) = self.modules.lock() {
            cache.insert(key.to_owned(), Arc::clone(&module));
        }
        Ok(module)
    }

    /// Runs one request against a plugin binary and returns its JSON response.
    pub fn call(
        &self,
        cache_key: &str,
        wasm_bytes: &[u8],
        request_json: &str,
    ) -> Result<String, String> {
        if request_json.len() > MAX_PLUGIN_INPUT_BYTES {
            return Err("plugin request was too large.".to_owned());
        }
        let module = self.compile(cache_key, wasm_bytes)?;
        let limits = StoreLimitsBuilder::new()
            .memory_size(MAX_PLUGIN_MEMORY_BYTES)
            .build();
        let mut store = Store::new(&self.engine, limits);
        store.limiter(|limits: &mut StoreLimits| limits);
        store
            .set_fuel(MAX_PLUGIN_FUEL)
            .map_err(|error| format!("could not configure plugin fuel: {error}"))?;
        let linker = Linker::<StoreLimits>::new(&self.engine);
        let instance = linker
            .instantiate_and_start(&mut store, &module)
            .map_err(|error| format!("plugin could not start: {error}"))?;
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or_else(|| "plugin does not export linear memory.".to_owned())?;
        let alloc = instance
            .get_typed_func::<i32, i32>(&store, "ansa_alloc")
            .map_err(|_| "plugin does not export ansa_alloc.".to_owned())?;
        let input_len = i32::try_from(request_json.len())
            .map_err(|_| "plugin request is too large.".to_owned())?;
        let input_ptr = alloc
            .call(&mut store, input_len)
            .map_err(|error| format!("plugin allocation failed: {error}"))?;
        if input_ptr < 0 {
            return Err("plugin returned an invalid input pointer.".to_owned());
        }
        memory
            .write(&mut store, input_ptr as usize, request_json.as_bytes())
            .map_err(|_| "plugin input buffer is out of bounds.".to_owned())?;
        let call = instance
            .get_typed_func::<(i32, i32), i32>(&store, "ansa_call")
            .map_err(|_| "plugin does not export ansa_call.".to_owned())?;
        let status = call
            .call(&mut store, (input_ptr, input_len))
            .map_err(|error| format!("plugin trapped: {error}"))?;
        if status != 0 {
            return Err(format!("plugin returned error status {status}."));
        }
        let result_ptr = instance
            .get_typed_func::<(), i32>(&store, "ansa_result_ptr")
            .map_err(|_| "plugin does not export ansa_result_ptr.".to_owned())?
            .call(&mut store, ())
            .map_err(|error| format!("plugin result pointer failed: {error}"))?;
        let result_len = instance
            .get_typed_func::<(), i32>(&store, "ansa_result_len")
            .map_err(|_| "plugin does not export ansa_result_len.".to_owned())?
            .call(&mut store, ())
            .map_err(|error| format!("plugin result length failed: {error}"))?;
        if result_ptr < 0 || result_len < 0 {
            return Err("plugin returned an invalid result pointer.".to_owned());
        }
        let result_len = result_len as usize;
        if result_len > MAX_PLUGIN_OUTPUT_BYTES {
            return Err(format!(
                "plugin response was larger than {MAX_PLUGIN_OUTPUT_BYTES} bytes."
            ));
        }
        let data = memory.data(&store);
        let start = result_ptr as usize;
        let end = start
            .checked_add(result_len)
            .ok_or_else(|| "plugin result pointer overflowed.".to_owned())?;
        if end > data.len() {
            return Err("plugin result buffer is out of bounds.".to_owned());
        }
        String::from_utf8(data[start..end].to_vec())
            .map_err(|_| "plugin returned a non-UTF-8 response.".to_owned())
    }
}

/// Computes the lowercase SHA-256 hex digest of a WASM artifact.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut encoded = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut encoded, "{byte:02x}");
    }
    encoded
}

/// Verifies that a WASM file matches the catalog package digest.
pub fn verify_wasm_bytes(bytes: &[u8], expected_sha256: &str) -> Result<(), String> {
    if bytes.len() > MAX_PLUGIN_WASM_BYTES {
        return Err(format!(
            "plugin binary is larger than {MAX_PLUGIN_WASM_BYTES} bytes."
        ));
    }
    let actual = sha256_hex(bytes);
    if actual != expected_sha256 {
        return Err("plugin binary SHA-256 does not match the package manifest.".to_owned());
    }
    Ok(())
}

/// Compiles a plugin once to verify that it is valid WebAssembly before
/// installation.
pub fn validate_wasm_bytes(bytes: &[u8]) -> Result<(), String> {
    let mut config = Config::default();
    config.consume_fuel(true);
    let engine = Engine::new(&config);
    let module = Module::new(&engine, bytes)
        .map_err(|error| format!("plugin is not valid WebAssembly: {error}"))?;
    for export in [
        "memory",
        "ansa_alloc",
        "ansa_call",
        "ansa_result_ptr",
        "ansa_result_len",
    ] {
        if module.get_export(export).is_none() {
            return Err(format!("plugin does not export {export}."));
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PluginOutputFile {
    #[serde(default)]
    results: Vec<PluginResultFile>,
    #[serde(default)]
    notice: Option<String>,
    #[serde(default)]
    remote: Option<PluginRemoteFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PluginResultFile {
    id: String,
    title: String,
    subtitle: String,
    badge: String,
    detail: String,
    target: String,
    #[serde(default)]
    swatch: Option<[u8; 3]>,
    #[serde(default)]
    section: Option<String>,
    action: PluginActionFile,
    #[serde(default)]
    secondary_actions: Vec<PluginSecondaryFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PluginSecondaryFile {
    label: String,
    action: PluginActionFile,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum PluginActionFile {
    OpenUrl {
        url: String,
    },
    OpenUri {
        uri: String,
    },
    Copy {
        text: String,
    },
    Media {
        command: String,
    },
    Run {
        program: String,
        args: Vec<String>,
        #[serde(default)]
        label: String,
        outcome: String,
    },
    Remote {
        remote: PluginRemoteFile,
    },
    SaveColor {
        hex: String,
        name: String,
    },
    SpotifyLogin,
    SpotifyLogout,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PluginRemoteFile {
    #[serde(default = "default_remote_kind")]
    kind: String,
    label: String,
    url: String,
    #[serde(default)]
    auth: Option<String>,
    #[serde(default)]
    accept: Option<String>,
    #[serde(default)]
    query: Option<String>,
}

fn clean_bounded(field: &str, value: &str, max: usize) -> Result<(), String> {
    if value.is_empty() || value.chars().count() > max || !is_single_line_clean(value) {
        return Err(format!("plugin returned an invalid {field}."));
    }
    Ok(())
}

fn require(extension: &InstalledExtension, permission: ExtensionPermission) -> Result<(), String> {
    if extension.permissions.contains(&permission) {
        Ok(())
    } else {
        Err(format!(
            "plugin “{}” returned an action that needs the “{}” permission, which is not declared.",
            extension.id,
            permission.label()
        ))
    }
}

fn validate_url_host(url: &str) -> Result<String, String> {
    if url.len() > 2048 || !is_valid_https_url(url) {
        return Err("plugin returned an invalid HTTPS request URL.".to_owned());
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return Err("plugin request URL must use HTTPS.".to_owned());
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.contains('@') || authority.contains(':') {
        return Err("plugin request URL cannot contain credentials or a custom port.".to_owned());
    }
    if authority.is_empty() {
        return Err("plugin request URL has no host.".to_owned());
    }
    Ok(authority.to_ascii_lowercase())
}

fn parse_remote(
    remote: PluginRemoteFile,
    extension: &InstalledExtension,
    current_query: &str,
) -> Result<PluginRemoteRequest, String> {
    require(extension, ExtensionPermission::Network)?;
    let host = validate_url_host(&remote.url)?;
    if !extension
        .allowed_hosts
        .iter()
        .any(|allowed| allowed == &host)
    {
        return Err(format!(
            "plugin requested host “{host}” which is not in the package's allowed_hosts."
        ));
    }
    let auth = PluginAuth::parse(remote.auth.as_deref().unwrap_or("none"))?;
    match auth {
        PluginAuth::GithubToken if host != "api.github.com" => {
            return Err("GitHub token auth is only allowed for api.github.com.".to_owned());
        }
        PluginAuth::SpotifyToken if host != "api.spotify.com" => {
            return Err("Spotify token auth is only allowed for api.spotify.com.".to_owned());
        }
        _ => {}
    }
    clean_bounded("remote kind", &remote.kind, 40)?;
    clean_bounded("remote label", &remote.label, 120)?;
    if let Some(accept) = &remote.accept
        && (accept.len() > 128 || accept.bytes().any(|byte| byte.is_ascii_control()))
    {
        return Err("plugin returned an invalid Accept header.".to_owned());
    }
    let query = match remote.query {
        Some(query) => query,
        None => current_query.to_owned(),
    };
    if query.chars().count() > crate::MAX_QUERY_CHARS {
        return Err("plugin remote query is too long.".to_owned());
    }
    Ok(PluginRemoteRequest {
        extension_id: extension.id.clone(),
        query,
        kind: remote.kind,
        label: remote.label,
        url: remote.url,
        auth,
        accept: remote.accept,
    })
}

fn canonical_swatch_color(hex: &str) -> bool {
    let trimmed = hex.trim().trim_start_matches('#');
    trimmed.len() == 6 && trimmed.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn parse_outcome(value: &str) -> Result<RunOutcome, String> {
    match value {
        "show_output" => Ok(RunOutcome::ShowOutput),
        "installed" => Ok(RunOutcome::Installed),
        "installed_casks" => Ok(RunOutcome::InstalledCasks),
        "outdated" => Ok(RunOutcome::Outdated),
        "search" => Ok(RunOutcome::Search),
        other => Err(format!(
            "plugin requested unknown run outcome “{}”.",
            truncate_chars(other, 32)
        )),
    }
}

fn parse_action(
    action: PluginActionFile,
    extension: &InstalledExtension,
    current_query: &str,
    brew_path: Option<&Path>,
) -> Result<ExtensionAction, String> {
    match action {
        PluginActionFile::OpenUrl { url } => {
            require(extension, ExtensionPermission::OpenLinks)?;
            if url.len() > 2048 || !is_valid_https_url(&url) {
                return Err("plugin returned an invalid HTTPS URL.".to_owned());
            }
            Ok(ExtensionAction::OpenUrl { url })
        }
        PluginActionFile::OpenUri { uri } => {
            require(extension, ExtensionPermission::OpenAppLinks)?;
            if !is_spotify_uri(&uri) {
                return Err("plugin returned a disallowed app URI.".to_owned());
            }
            Ok(ExtensionAction::OpenUri { uri })
        }
        PluginActionFile::Copy { text } => {
            require(extension, ExtensionPermission::Clipboard)?;
            if text.len() > 4096
                || text.chars().any(|character| {
                    character.is_control()
                        && character != '\n'
                        && character != '\t'
                        && character != '\r'
                })
            {
                return Err("plugin returned invalid clipboard text.".to_owned());
            }
            Ok(ExtensionAction::Copy { text })
        }
        PluginActionFile::Media { command } => {
            require(extension, ExtensionPermission::MediaControls)?;
            let command = match command.as_str() {
                "play-pause" => MediaCommand::PlayPause,
                "next" => MediaCommand::Next,
                "previous" => MediaCommand::Previous,
                "stop" => MediaCommand::Stop,
                _ => return Err("plugin requested an unknown media command.".to_owned()),
            };
            Ok(ExtensionAction::Media { command })
        }
        PluginActionFile::Run {
            program,
            args,
            label,
            outcome,
        } => {
            require(extension, ExtensionPermission::RunLocalCommands)?;
            if program != "brew" {
                return Err(format!(
                    "plugin requested disallowed program “{}”; only brew is available through this capability.",
                    truncate_chars(&program, 32)
                ));
            }
            let path = brew_path.ok_or_else(|| {
                "plugin requested a brew command, but Homebrew is not available.".to_owned()
            })?;
            if args.len() > 32 || args.iter().any(|arg| arg.len() > 256 || arg.contains('\0')) {
                return Err("plugin returned invalid brew arguments.".to_owned());
            }
            if label.chars().count() > 120 || !is_single_line_clean(&label) && !label.is_empty() {
                return Err("plugin returned an invalid command label.".to_owned());
            }
            Ok(ExtensionAction::Run {
                program: path.to_path_buf(),
                args,
                label,
                outcome: parse_outcome(&outcome)?,
            })
        }
        PluginActionFile::Remote { remote } => {
            let request = parse_remote(remote, extension, current_query)?;
            Ok(ExtensionAction::Remote {
                load: RemoteLoad::Plugin(request),
            })
        }
        PluginActionFile::SaveColor { hex, name } => {
            require(extension, ExtensionPermission::State)?;
            if !canonical_swatch_color(&hex)
                || name.chars().count() > 48
                || !is_single_line_clean(&name)
            {
                return Err("plugin returned an invalid saved color.".to_owned());
            }
            Ok(ExtensionAction::SaveColor { hex, name })
        }
        PluginActionFile::SpotifyLogin => {
            require(extension, ExtensionPermission::SpotifyAccount)?;
            Ok(ExtensionAction::SpotifyLogin)
        }
        PluginActionFile::SpotifyLogout => {
            require(extension, ExtensionPermission::SpotifyAccount)?;
            Ok(ExtensionAction::SpotifyLogout)
        }
    }
}

/// Parses, validates and permission-checks a plugin JSON response.
pub fn parse_plugin_output(
    raw_json: &str,
    extension: &InstalledExtension,
    current_query: &str,
    brew_path: Option<&Path>,
) -> Result<ExtensionOutput, String> {
    if raw_json.len() > MAX_PLUGIN_OUTPUT_BYTES {
        return Err("plugin response was too large.".to_owned());
    }
    let file: PluginOutputFile =
        serde_json::from_str(raw_json).map_err(|_| "plugin returned malformed JSON.".to_owned())?;
    if file.results.len() > 64 {
        return Err("plugin returned more than 64 results.".to_owned());
    }
    let mut results = Vec::with_capacity(file.results.len());
    for row in file.results {
        if row.id.is_empty()
            || row.id.chars().count() > 128
            || row.title.chars().count() > 512
            || row.subtitle.chars().count() > 1024
            || row.badge.chars().count() > 32
            || row.detail.chars().count() > 8192
            || row.target.chars().count() > 8192
            || row
                .section
                .as_deref()
                .is_some_and(|section| section.chars().count() > 96)
        {
            return Err("plugin returned a result with invalid field sizes.".to_owned());
        }
        if row.title.trim().is_empty() || row.subtitle.trim().is_empty() {
            return Err("plugin returned a result without a title or subtitle.".to_owned());
        }
        if row.secondary_actions.len() > 8 {
            return Err("plugin returned more than 8 secondary actions.".to_owned());
        }
        let action = parse_action(row.action, extension, current_query, brew_path)?;
        let mut secondary_actions = Vec::with_capacity(row.secondary_actions.len());
        for secondary in row.secondary_actions {
            clean_bounded("secondary action label", &secondary.label, 48)?;
            let action = parse_action(secondary.action, extension, current_query, brew_path)?;
            secondary_actions.push(ExtensionSecondaryAction::new(secondary.label, action));
        }
        results.push(ExtensionResult {
            id: row.id,
            title: row.title,
            subtitle: row.subtitle,
            badge: row.badge,
            detail: row.detail,
            target: row.target,
            swatch: row.swatch,
            section: row.section,
            action,
            secondary_actions,
        });
    }
    let remote = file
        .remote
        .map(|remote| parse_remote(remote, extension, current_query).map(RemoteLoad::Plugin))
        .transpose()?;
    let notice = file
        .notice
        .map(|notice| truncate_chars(notice.trim(), 512))
        .filter(|notice| !notice.is_empty());
    let mut output = ExtensionOutput {
        results,
        notice,
        remote,
    };
    if let Some(section) = output
        .results
        .iter_mut()
        .find_map(|result| result.section.as_mut())
    {
        *section = truncate_chars(section, 48);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sandbox_rejects_imports() {
        let runtime = PluginRuntime::new();
        let wat = br#"(module
            (import "env" "host_call" (func $host_call))
            (memory (export "memory") 1)
            (func (export "ansa_alloc") (param i32) (result i32) i32.const 0)
            (func (export "ansa_call") (param i32 i32) (result i32)
                call $host_call
                i32.const 0)
            (func (export "ansa_result_ptr") (result i32) i32.const 0)
            (func (export "ansa_result_len") (result i32) i32.const 0))"#;
        let error = runtime.call("imports", wat, "{}").unwrap_err();
        assert!(
            error.contains("could not start") || error.contains("unknown import"),
            "{error}"
        );
    }

    #[test]
    fn sandbox_traps_runaway_loop() {
        let runtime = PluginRuntime::new();
        let wat = br#"(module
            (memory (export "memory") 1)
            (func (export "ansa_alloc") (param i32) (result i32) i32.const 0)
            (func (export "ansa_call") (param i32 i32) (result i32)
                (loop $l (br $l))
                i32.const 0)
            (func (export "ansa_result_ptr") (result i32) i32.const 0)
            (func (export "ansa_result_len") (result i32) i32.const 0))"#;
        let error = runtime.call("trap", wat, "{}").unwrap_err();
        assert!(
            error.contains("trapped") || error.contains("fuel"),
            "{error}"
        );
    }
}
