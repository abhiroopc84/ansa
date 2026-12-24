//! Extension catalog and official package manifests downloaded from
//! `useansa/extensions`.
//!
//! Catalog packages are declarative metadata only. They select one of the
//! reviewed host runtimes (`color`, `spotify`, `github`, `brew`) and cannot
//! carry code or add new action types. Each package lives at
//! `<folder>/extension.json` so every extension folder is self-contained.

use std::path::PathBuf;

use serde::Deserialize;

use crate::ExtensionKind;
use crate::manifest::{
    CommandSummary, ExtensionPermission, MAX_COMMANDS, MAX_DESCRIPTION_CHARS, MAX_ICON_CHARS,
    MAX_ID_CHARS, MAX_KEYWORDS, MAX_NAME_CHARS, MAX_SUBTITLE_CHARS, MAX_TITLE_CHARS,
    MAX_VERSION_CHARS, RESERVED_IDS,
};
use crate::templates::{is_single_line_clean, is_slug, is_trigger, is_valid_https_url};

/// Default catalog index URL.
pub const EXTENSION_CATALOG_URL: &str =
    "https://raw.githubusercontent.com/useansa/extensions/main/index.json";
/// Environment override for testing or a reviewed mirror. HTTPS and loopback
/// HTTP (`127.0.0.1`) are accepted.
pub const EXTENSION_CATALOG_URL_ENV: &str = "ANSA_EXTENSIONS_CATALOG_URL";
/// Directory under `<data_dir>/extensions` where installed official packages live.
pub const CATALOG_DIR: &str = "catalog";
/// Maximum catalog index body size.
pub const MAX_CATALOG_BYTES: usize = 256 * 1024;
/// Maximum single package manifest size.
pub const MAX_CATALOG_PACKAGE_BYTES: usize = 32 * 1024;
/// Maximum entries in the catalog index.
pub const MAX_CATALOG_ENTRIES: usize = 64;

/// Catalog packages are executable WebAssembly plugins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtensionRuntime {
    Wasm,
}

impl ExtensionRuntime {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "wasm" => Ok(Self::Wasm),
            other => Err(format!(
                "runtime “{}” is not supported by this version of ansa; catalog packages must use \"wasm\"",
                crate::truncate_chars(other, 32)
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wasm => "wasm",
        }
    }

    pub fn kind(self) -> ExtensionKind {
        ExtensionKind::Wasm
    }
}

/// SHA-256-pinned WebAssembly artifact inside the extension folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogWasm {
    pub entry: String,
    pub sha256: String,
}

/// One extension entry in the remote catalog index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub icon: Option<String>,
    pub runtime: ExtensionRuntime,
    pub path: String,
}

/// Parsed remote catalog index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionCatalog {
    pub schema_version: u32,
    pub extensions: Vec<CatalogEntry>,
}

/// Full metadata package downloaded and installed from the catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPackage {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub author: Option<String>,
    pub icon: Option<String>,
    pub keywords: Vec<String>,
    pub placeholder: String,
    pub runtime: ExtensionRuntime,
    pub wasm: CatalogWasm,
    pub permissions: Vec<ExtensionPermission>,
    pub allowed_hosts: Vec<String>,
    pub commands: Vec<CommandSummary>,
}

impl CatalogPackage {
    /// Checks that a downloaded package is the catalog entry it claims to be.
    pub fn matches_entry(&self, entry: &CatalogEntry) -> Result<(), String> {
        if self.id != entry.id || self.runtime != entry.runtime || self.version != entry.version {
            return Err(format!(
                "catalog package does not match its index entry for “{}”",
                entry.id
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogIndexFile {
    schema_version: u32,
    extensions: Vec<CatalogEntryFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogEntryFile {
    id: String,
    name: String,
    version: String,
    description: String,
    #[serde(default)]
    icon: Option<String>,
    runtime: String,
    path: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogPackageFile {
    schema_version: u32,
    id: String,
    name: String,
    version: String,
    description: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    keywords: Vec<String>,
    placeholder: String,
    runtime: String,
    wasm: CatalogWasmFile,
    #[serde(default)]
    permissions: Vec<String>,
    #[serde(default)]
    allowed_hosts: Vec<String>,
    commands: Vec<CatalogCommandFile>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogWasmFile {
    entry: String,
    sha256: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CatalogCommandFile {
    title: String,
    subtitle: String,
}

fn check_text(field: &str, value: &str, max_chars: usize) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("{field} must not be empty"));
    }
    if value.chars().count() > max_chars {
        return Err(format!("{field} exceeds {max_chars} characters"));
    }
    if !is_single_line_clean(value) {
        return Err(format!(
            "{field} must be a single line without control characters"
        ));
    }
    Ok(())
}

fn check_version(value: &str) -> Result<(), String> {
    check_text("version", value, MAX_VERSION_CHARS)?;
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_'))
    {
        return Err(
            "version may contain only ASCII letters, digits, '.', '+', '-' or '_'".to_owned(),
        );
    }
    Ok(())
}

fn valid_catalog_path(path: &str) -> bool {
    if path.len() > 96 {
        return false;
    }
    let Some((folder, file)) = path.split_once('/') else {
        return false;
    };
    if file != "extension.json" || file.contains('/') {
        return false;
    }
    let bytes = folder.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 32
        && bytes[0].is_ascii_lowercase()
        && bytes[bytes.len() - 1].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || *byte == b'-')
}

fn valid_catalog_url(url: &str) -> bool {
    if url.len() > 512 || !is_single_line_clean(url) {
        return false;
    }
    if is_valid_https_url(url) {
        return true;
    }
    let Some(rest) = url.strip_prefix("http://127.0.0.1:") else {
        return false;
    };
    let Some((port, path)) = rest.split_once('/') else {
        return false;
    };
    !port.is_empty()
        && port.len() <= 5
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|port| port != 0)
        && !path.contains('?')
        && !path.contains('#')
}

/// Catalog index URL for this process: default `useansa/extensions` or a valid
/// `ANSA_EXTENSIONS_CATALOG_URL` override.
pub fn extension_catalog_url() -> String {
    if let Ok(value) = std::env::var(EXTENSION_CATALOG_URL_ENV) {
        let trimmed = value.trim();
        if valid_catalog_url(trimmed) {
            return trimmed.to_owned();
        }
    }
    EXTENSION_CATALOG_URL.to_owned()
}

/// Base URL of the catalog repository derived from the index URL.
pub fn catalog_base_url(catalog_url: &str) -> Result<String, String> {
    if !valid_catalog_url(catalog_url) {
        return Err("extension catalog URL must be HTTPS or loopback HTTP.".to_owned());
    }
    let Some(index) = catalog_url.rfind('/') else {
        return Err("extension catalog URL has no repository path.".to_owned());
    };
    Ok(catalog_url[..=index].to_owned())
}

/// Resolves a validated folder-relative package path against the catalog base.
pub fn catalog_package_url(base_url: &str, entry: &CatalogEntry) -> Result<String, String> {
    if !valid_catalog_path(&entry.path) {
        return Err(format!(
            "catalog entry “{}” has an invalid extension folder path.",
            entry.id
        ));
    }
    let base = base_url.trim_end_matches('/');
    let base_with_slash = format!("{base}/");
    if !valid_catalog_url(&base_with_slash) {
        return Err("extension catalog base URL is invalid.".to_owned());
    }
    let url = format!("{base_with_slash}{}", entry.path);
    if url.len() > 512 || !valid_catalog_url(&url) {
        return Err("resolved extension package URL is invalid.".to_owned());
    }
    Ok(url)
}

fn parse_permission(value: &str) -> Result<ExtensionPermission, String> {
    match value {
        "open_links" => Ok(ExtensionPermission::OpenLinks),
        "open_app_links" => Ok(ExtensionPermission::OpenAppLinks),
        "clipboard" => Ok(ExtensionPermission::Clipboard),
        "run_local_commands" => Ok(ExtensionPermission::RunLocalCommands),
        "network" => Ok(ExtensionPermission::Network),
        "media_controls" => Ok(ExtensionPermission::MediaControls),
        "state" => Ok(ExtensionPermission::State),
        "spotify_account" => Ok(ExtensionPermission::SpotifyAccount),
        other => Err(format!(
            "unknown permission “{}”",
            crate::truncate_chars(other, 32)
        )),
    }
}

fn valid_wasm_entry(value: &str) -> bool {
    if value.len() < 6 || value.len() > 64 || !value.ends_with(".wasm") || value.starts_with('.') {
        return false;
    }
    value.bytes().all(|byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'.' | b'_' | b'-')
    })
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

fn valid_allowed_host(value: &str) -> bool {
    if value.is_empty() || value.len() > 253 || value.contains(' ') || value.ends_with('.') {
        return false;
    }
    value.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    })
}

/// Parses and validates the remote catalog index.
pub fn parse_extension_catalog(body: &str) -> Result<ExtensionCatalog, String> {
    if body.len() > MAX_CATALOG_BYTES {
        return Err("extension catalog response was too large and was ignored.".to_owned());
    }
    let file: CatalogIndexFile = serde_json::from_str(body)
        .map_err(|_| "extension catalog was not valid JSON.".to_owned())?;
    if file.schema_version != 1 {
        return Err(format!(
            "extension catalog schema_version {} is not supported.",
            file.schema_version
        ));
    }
    if file.extensions.len() > MAX_CATALOG_ENTRIES {
        return Err(format!(
            "extension catalog has more than {MAX_CATALOG_ENTRIES} entries."
        ));
    }
    let mut extensions = Vec::with_capacity(file.extensions.len());
    let mut ids = std::collections::BTreeSet::new();
    for entry in file.extensions {
        check_text("id", &entry.id, MAX_ID_CHARS)?;
        if !is_slug(&entry.id, MAX_ID_CHARS) || RESERVED_IDS.contains(&entry.id.as_str()) {
            return Err(format!("catalog id “{}” is invalid.", entry.id));
        }
        if !ids.insert(entry.id.clone()) {
            return Err(format!("catalog repeats extension id “{}”.", entry.id));
        }
        check_text("name", &entry.name, MAX_NAME_CHARS)?;
        check_version(&entry.version)?;
        check_text("description", &entry.description, MAX_DESCRIPTION_CHARS)?;
        if let Some(icon) = &entry.icon {
            check_text("icon", icon, MAX_ICON_CHARS)?;
        }
        if !valid_catalog_path(&entry.path) {
            return Err(format!(
                "catalog entry “{}” has an invalid extension folder path.",
                entry.id
            ));
        }
        let runtime = ExtensionRuntime::parse(&entry.runtime)?;
        extensions.push(CatalogEntry {
            id: entry.id,
            name: entry.name,
            version: entry.version,
            description: entry.description,
            icon: entry.icon,
            runtime,
            path: entry.path,
        });
    }
    Ok(ExtensionCatalog {
        schema_version: file.schema_version,
        extensions,
    })
}

/// Parses and validates a single downloaded extension package manifest.
pub fn parse_catalog_package(body: &str) -> Result<CatalogPackage, String> {
    if body.len() > MAX_CATALOG_PACKAGE_BYTES {
        return Err("extension package was too large and was ignored.".to_owned());
    }
    let file: CatalogPackageFile = serde_json::from_str(body)
        .map_err(|_| "extension package was not valid JSON.".to_owned())?;
    if file.schema_version != 1 {
        return Err(format!(
            "extension package schema_version {} is not supported.",
            file.schema_version
        ));
    }
    check_text("id", &file.id, MAX_ID_CHARS)?;
    if !is_slug(&file.id, MAX_ID_CHARS) || RESERVED_IDS.contains(&file.id.as_str()) {
        return Err(format!("package id “{}” is invalid.", file.id));
    }
    check_text("name", &file.name, MAX_NAME_CHARS)?;
    check_version(&file.version)?;
    check_text("description", &file.description, MAX_DESCRIPTION_CHARS)?;
    if let Some(author) = &file.author {
        check_text("author", author, 48)?;
    }
    if let Some(icon) = &file.icon {
        check_text("icon", icon, MAX_ICON_CHARS)?;
    }
    check_text("placeholder", &file.placeholder, 160)?;
    if file.keywords.len() > MAX_KEYWORDS {
        return Err(format!("keywords allows at most {MAX_KEYWORDS} entries."));
    }
    let mut keywords = std::collections::BTreeSet::new();
    for keyword in &file.keywords {
        if !is_trigger(keyword) {
            return Err(format!(
                "keyword “{}” is invalid.",
                crate::truncate_chars(keyword, 24)
            ));
        }
        if !keywords.insert(keyword.clone()) {
            return Err(format!("keyword “{keyword}” is repeated."));
        }
    }
    let runtime = ExtensionRuntime::parse(&file.runtime)?;
    if !valid_wasm_entry(&file.wasm.entry) {
        return Err(
            "wasm.entry must be a single lowercase .wasm file name in the extension folder."
                .to_owned(),
        );
    }
    if !valid_sha256(&file.wasm.sha256) {
        return Err("wasm.sha256 must be a 64-character lowercase hex digest.".to_owned());
    }
    let mut permissions = Vec::with_capacity(file.permissions.len());
    for value in &file.permissions {
        let permission = parse_permission(value)?;
        if permissions.contains(&permission) {
            return Err(format!("permission “{value}” is repeated."));
        }
        permissions.push(permission);
    }
    if file.allowed_hosts.len() > 16 {
        return Err("allowed_hosts allows at most 16 entries.".to_owned());
    }
    let mut allowed_hosts = std::collections::BTreeSet::new();
    for host in &file.allowed_hosts {
        if !valid_allowed_host(host) {
            return Err(format!(
                "allowed host “{}” is invalid.",
                crate::truncate_chars(host, 64)
            ));
        }
        if !allowed_hosts.insert(host.clone()) {
            return Err(format!("allowed host “{host}” is repeated."));
        }
    }
    let has_network = permissions.contains(&ExtensionPermission::Network);
    if has_network && file.allowed_hosts.is_empty() {
        return Err("network permission requires at least one allowed_hosts entry.".to_owned());
    }
    if !has_network && !file.allowed_hosts.is_empty() {
        return Err("allowed_hosts requires the network permission.".to_owned());
    }
    if file.commands.is_empty() || file.commands.len() > MAX_COMMANDS {
        return Err(format!(
            "commands must contain between 1 and {MAX_COMMANDS} entries."
        ));
    }
    let mut commands = Vec::with_capacity(file.commands.len());
    for command in file.commands {
        check_text("command title", &command.title, MAX_TITLE_CHARS)?;
        check_text("command subtitle", &command.subtitle, MAX_SUBTITLE_CHARS)?;
        commands.push(CommandSummary {
            title: command.title,
            subtitle: command.subtitle,
        });
    }
    Ok(CatalogPackage {
        schema_version: file.schema_version,
        id: file.id,
        name: file.name,
        version: file.version,
        description: file.description,
        author: file.author,
        icon: file.icon,
        keywords: file.keywords,
        placeholder: file.placeholder,
        runtime,
        wasm: CatalogWasm {
            entry: file.wasm.entry,
            sha256: file.wasm.sha256,
        },
        permissions,
        allowed_hosts: file.allowed_hosts,
        commands,
    })
}

/// Resolves the pinned WASM artifact URL inside the same extension folder.
pub fn catalog_wasm_url(
    base_url: &str,
    entry: &CatalogEntry,
    package: &CatalogPackage,
) -> Result<String, String> {
    if !valid_catalog_path(&entry.path) {
        return Err(format!(
            "catalog entry “{}” has an invalid extension folder path.",
            entry.id
        ));
    }
    if !valid_wasm_entry(&package.wasm.entry) {
        return Err("package wasm.entry is invalid.".to_owned());
    }
    let folder = entry
        .path
        .split_once('/')
        .map(|(folder, _)| folder)
        .ok_or_else(|| "catalog entry has no extension folder.".to_owned())?;
    let base = base_url.trim_end_matches('/');
    let base_with_slash = format!("{base}/");
    if !valid_catalog_url(&base_with_slash) {
        return Err("extension catalog base URL is invalid.".to_owned());
    }
    let url = format!("{base_with_slash}{folder}/{}", package.wasm.entry);
    if url.len() > 512 || !valid_catalog_url(&url) {
        return Err("resolved extension plugin URL is invalid.".to_owned());
    }
    Ok(url)
}

/// Path of an installed catalog package manifest inside `<data_dir>/extensions/catalog`.
pub fn catalog_package_path(data_dir: &std::path::Path, id: &str) -> Result<PathBuf, String> {
    if !is_slug(id, MAX_ID_CHARS) {
        return Err("extension id is invalid.".to_owned());
    }
    Ok(data_dir
        .join(crate::EXTENSIONS_DIR)
        .join(CATALOG_DIR)
        .join(format!("{id}.json")))
}

/// Path of the installed WebAssembly artifact stored beside the manifest.
pub fn catalog_wasm_path(data_dir: &std::path::Path, id: &str) -> Result<PathBuf, String> {
    if !is_slug(id, MAX_ID_CHARS) {
        return Err("extension id is invalid.".to_owned());
    }
    Ok(data_dir
        .join(crate::EXTENSIONS_DIR)
        .join(CATALOG_DIR)
        .join(format!("{id}.wasm")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const INDEX: &str = r#"{
        "schema_version": 1,
        "extensions": [{
            "id": "color",
            "name": "Color Picker",
            "version": "2.0.0",
            "description": "Convert colors.",
            "icon": "palette",
            "runtime": "wasm",
            "path": "color-picker/extension.json"
        }]
    }"#;

    const PACKAGE: &str = r#"{
        "schema_version": 1,
        "id": "color",
        "name": "Color Picker",
        "version": "2.0.0",
        "description": "Convert colors.",
        "author": "ansa",
        "icon": "palette",
        "keywords": ["color", "palette"],
        "placeholder": "Enter a color",
        "runtime": "wasm",
        "wasm": { "entry": "extension.wasm", "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" },
        "permissions": ["clipboard", "state"],
        "commands": [{ "title": "Convert colors", "subtitle": "HEX, RGB" }]
    }"#;

    #[test]
    fn parses_catalog_index_and_packages() {
        let catalog = parse_extension_catalog(INDEX).unwrap();
        assert_eq!(catalog.extensions.len(), 1);
        assert_eq!(catalog.extensions[0].runtime, ExtensionRuntime::Wasm);
        assert_eq!(catalog.extensions[0].path, "color-picker/extension.json");
        let package = parse_catalog_package(PACKAGE).unwrap();
        assert_eq!(package.id, "color");
        assert_eq!(package.runtime.kind(), ExtensionKind::Wasm);
        assert_eq!(package.wasm.entry, "extension.wasm");
        package.matches_entry(&catalog.extensions[0]).unwrap();
        let base = catalog_base_url(EXTENSION_CATALOG_URL).unwrap();
        assert_eq!(
            catalog_package_url(&base, &catalog.extensions[0]).unwrap(),
            "https://raw.githubusercontent.com/useansa/extensions/main/color-picker/extension.json"
        );
    }

    #[test]
    fn rejects_unsafe_paths_and_unknown_packages() {
        for path in [
            "../color/extension.json",
            "color/../extension.json",
            "color/other.json",
            "color/nested/extension.json",
            "/color/extension.json",
            "Color/extension.json",
            r"color\extension.json",
        ] {
            assert!(!valid_catalog_path(path), "{path}");
        }
        assert!(
            parse_extension_catalog(
                &INDEX.replace("color-picker/extension.json", "../x/extension.json")
            )
            .is_err()
        );
        assert!(
            parse_extension_catalog(
                &INDEX.replace("\"runtime\": \"wasm\"", "\"runtime\": \"unknown\"")
            )
            .is_err()
        );
        assert!(parse_catalog_package(&PACKAGE.replace("\"clipboard\"", "\"shell\"")).is_err());
        assert!(
            parse_catalog_package(
                &PACKAGE.replace("\"runtime\": \"wasm\"", "\"runtime\": \"script\"")
            )
            .is_err()
        );
        assert!(
            parse_catalog_package(&PACKAGE.replace("\"id\": \"color\"", "\"id\": \"manage\""))
                .is_err()
        );
        assert!(
            parse_catalog_package(&PACKAGE.replace("extension.wasm", "../escape.wasm")).is_err()
        );
        assert!(parse_catalog_package(&PACKAGE.replace(&"a".repeat(64), &"A".repeat(64))).is_err());
        assert!(
            parse_catalog_package(&PACKAGE.replace(
                "\"permissions\": [\"clipboard\", \"state\"]",
                "\"permissions\": [\"network\"]"
            ))
            .is_err()
        );
        assert!(catalog_base_url("http://example.com/index.json").is_err());
        assert!(
            catalog_base_url(
                "https://raw.githubusercontent.com/useansa/extensions/main/index.json"
            )
            .is_ok()
        );
        let loopback_base = catalog_base_url("http://127.0.0.1:8000/index.json").unwrap();
        assert_eq!(
            catalog_package_url(
                &loopback_base,
                &parse_extension_catalog(INDEX).unwrap().extensions[0]
            )
            .unwrap(),
            "http://127.0.0.1:8000/color-picker/extension.json"
        );
    }
}
