//! Declarative manifest schema and validation for user-installed extensions.
//!
//! A manifest is data, never code. It can only ask ansa to open an HTTPS URL or
//! copy text; there is no process, filesystem, network or storage action.

use serde::{Deserialize, Serialize};

use crate::templates::{
    expand_template, is_https_placeholder_template, is_single_line_clean, is_slug, is_trigger,
    is_valid_https_url, percent_encode, truncate_chars, validate_template,
};

pub const MAX_ID_CHARS: usize = 32;
pub const MAX_NAME_CHARS: usize = 48;
pub const MAX_VERSION_CHARS: usize = 20;
pub const MAX_DESCRIPTION_CHARS: usize = 160;
pub const MAX_AUTHOR_CHARS: usize = 48;
pub const MAX_ICON_CHARS: usize = 24;
pub const MAX_KEYWORDS: usize = 6;
pub const MAX_COMMANDS: usize = 24;
pub const MAX_COMMAND_KEYWORDS: usize = 4;
pub const MAX_TITLE_CHARS: usize = 64;
pub const MAX_SUBTITLE_CHARS: usize = 120;
pub const MAX_URL_TEMPLATE_CHARS: usize = 512;
pub const MAX_COPY_TEMPLATE_CHARS: usize = 2048;

pub const RESERVED_IDS: &[&str] = &["manage", "extension", "extensions", "ext"];

/// A manifest as written in `<data_dir>/extensions/<file>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    pub commands: Vec<ManifestCommand>,
}

/// One searchable command in a declarative extension.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestCommand {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub requires_query: bool,
    pub action: ManifestAction,
}

/// The complete action vocabulary for third-party manifests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ManifestAction {
    /// Open an HTTPS URL. `{query}` is percent-encoded before substitution.
    OpenUrl { url: String },
    /// Copy plain text. `{query}` is inserted verbatim.
    Copy { text: String },
}

/// A capability shown to the user before an extension is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ExtensionPermission {
    OpenLinks,
    OpenAppLinks,
    Clipboard,
    RunLocalCommands,
    Network,
    MediaControls,
    State,
    SpotifyAccount,
}

impl ExtensionPermission {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenLinks => "Open HTTPS links in your browser",
            Self::OpenAppLinks => "Open app links such as spotify:",
            Self::Clipboard => "Copy results to your clipboard",
            Self::RunLocalCommands => "Run first-party local commands (no shell)",
            Self::Network => "Make user-initiated API requests to the extension's allowed hosts",
            Self::MediaControls => "Send media control keys to the operating system",
            Self::State => "Save extension state in this ansa profile",
            Self::SpotifyAccount => "Log in with Spotify and use your Spotify account",
        }
    }

    pub fn is_builtin_only(self) -> bool {
        matches!(
            self,
            Self::OpenAppLinks
                | Self::RunLocalCommands
                | Self::Network
                | Self::MediaControls
                | Self::State
                | Self::SpotifyAccount
        )
    }
}

/// One display-only command summary for the extension preview pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSummary {
    pub title: String,
    pub subtitle: String,
}

fn check_line(field: &str, value: &str, max_chars: usize) -> Result<(), String> {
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

fn validate_keywords(
    field: &str,
    keywords: &[String],
    max_count: usize,
    require_trigger: bool,
) -> Result<(), String> {
    if keywords.len() > max_count {
        return Err(format!("{field} allows at most {max_count} entries"));
    }
    let mut seen = std::collections::BTreeSet::new();
    for keyword in keywords {
        let valid = if require_trigger {
            is_trigger(keyword)
        } else {
            !keyword.is_empty()
                && keyword.chars().count() <= 24
                && !keyword.chars().any(|c| c.is_control() || c.is_whitespace())
        };
        if !valid {
            return Err(format!(
                "{field} entry “{}” is invalid ({})",
                truncate_chars(keyword, 24),
                if require_trigger {
                    "use 2-24 lowercase letters, digits or hyphens"
                } else {
                    "use 1-24 characters without spaces"
                }
            ));
        }
        if !seen.insert(keyword.as_str()) {
            return Err(format!("{field} repeats “{keyword}”"));
        }
    }
    Ok(())
}

impl ExtensionManifest {
    /// Parses and validates a manifest JSON document.
    pub fn parse(json: &str) -> Result<Self, String> {
        let manifest: Self =
            serde_json::from_str(json).map_err(|error| format!("invalid JSON: {error}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Validates every field without changing the manifest.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != crate::EXTENSION_SCHEMA_VERSION {
            return Err(format!(
                "unsupported schema_version {} (expected {})",
                self.schema_version,
                crate::EXTENSION_SCHEMA_VERSION
            ));
        }
        if !is_slug(&self.id, MAX_ID_CHARS) {
            return Err("id must be 1-32 lowercase letters, digits or hyphens".to_owned());
        }
        if RESERVED_IDS.contains(&self.id.as_str()) {
            return Err(format!("id “{}” is reserved", self.id));
        }
        check_line("name", &self.name, MAX_NAME_CHARS)?;
        if self.version.is_empty()
            || self.version.len() > MAX_VERSION_CHARS
            || !self.version.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-' | b'_')
            })
        {
            return Err("version must be 1-20 ASCII letters, digits or . + - _".to_owned());
        }
        check_line("description", &self.description, MAX_DESCRIPTION_CHARS)?;
        if let Some(author) = &self.author {
            check_line("author", author, MAX_AUTHOR_CHARS)?;
        }
        if let Some(icon) = &self.icon
            && (icon.is_empty()
                || icon.len() > MAX_ICON_CHARS
                || !icon.bytes().all(|byte| {
                    byte.is_ascii_lowercase()
                        || byte.is_ascii_digit()
                        || byte == b'-'
                        || byte == b'_'
                }))
        {
            return Err("icon must be 1-24 lowercase letters, digits, '-' or '_'".to_owned());
        }
        validate_keywords("keywords", &self.keywords, MAX_KEYWORDS, true)?;
        if self.keywords.iter().any(|keyword| keyword == &self.id) {
            return Err("keywords must not repeat the extension id".to_owned());
        }
        if self.commands.is_empty() {
            return Err("at least one command is required".to_owned());
        }
        if self.commands.len() > MAX_COMMANDS {
            return Err(format!("at most {MAX_COMMANDS} commands are allowed"));
        }
        let mut ids = std::collections::BTreeSet::new();
        for (index, command) in self.commands.iter().enumerate() {
            let context = format!("commands[{index}]");
            if !is_slug(&command.id, MAX_ID_CHARS) {
                return Err(format!("{context}.id must be a lowercase slug"));
            }
            if !ids.insert(command.id.as_str()) {
                return Err(format!("{context}.id repeats “{}”", command.id));
            }
            check_line(&format!("{context}.title"), &command.title, MAX_TITLE_CHARS)?;
            validate_template(&command.title)
                .map_err(|error| format!("{context}.title: {error}"))?;
            if let Some(subtitle) = &command.subtitle {
                check_line(&format!("{context}.subtitle"), subtitle, MAX_SUBTITLE_CHARS)?;
                validate_template(subtitle)
                    .map_err(|error| format!("{context}.subtitle: {error}"))?;
            }
            validate_keywords(
                &format!("{context}.keywords"),
                &command.keywords,
                MAX_COMMAND_KEYWORDS,
                false,
            )?;
            match &command.action {
                ManifestAction::OpenUrl { url } => {
                    if url.len() > MAX_URL_TEMPLATE_CHARS {
                        return Err(format!(
                            "{context}.action.url exceeds {MAX_URL_TEMPLATE_CHARS} characters"
                        ));
                    }
                    validate_template(url)
                        .map_err(|error| format!("{context}.action.url: {error}"))?;
                    if !is_https_placeholder_template(url) {
                        return Err(format!(
                            "{context}.action.url must be an https:// URL without whitespace or control characters"
                        ));
                    }
                }
                ManifestAction::Copy { text } => {
                    if text.is_empty() || text.len() > MAX_COPY_TEMPLATE_CHARS {
                        return Err(format!(
                            "{context}.action.text must be 1-{MAX_COPY_TEMPLATE_CHARS} bytes"
                        ));
                    }
                    validate_template(text)
                        .map_err(|error| format!("{context}.action.text: {error}"))?;
                }
            }
        }
        Ok(())
    }

    /// Permissions implied by the manifest's command actions.
    pub fn permissions(&self) -> Vec<ExtensionPermission> {
        let mut permissions = Vec::new();
        for command in &self.commands {
            let permission = match command.action {
                ManifestAction::OpenUrl { .. } => ExtensionPermission::OpenLinks,
                ManifestAction::Copy { .. } => ExtensionPermission::Clipboard,
            };
            if !permissions.contains(&permission) {
                permissions.push(permission);
            }
        }
        permissions
    }

    pub fn command_summaries(&self) -> Vec<CommandSummary> {
        self.commands
            .iter()
            .map(|command| CommandSummary {
                title: truncate_chars(&command.title.replace("{query}", "…"), 56),
                subtitle: command
                    .subtitle
                    .as_deref()
                    .map(|subtitle| subtitle.replace("{query}", "…"))
                    .unwrap_or_else(|| match command.action {
                        ManifestAction::OpenUrl { .. } => "Open link in browser".to_owned(),
                        ManifestAction::Copy { .. } => "Copy text".to_owned(),
                    }),
            })
            .collect()
    }
}

/// Expands a manifest command for `input` (assumed non-empty when
/// `requires_query` is set). Returns `None` if the expanded URL would be
/// unsafe, which cannot happen for a validated manifest but is still checked.
pub fn expand_command(command: &ManifestCommand, input: &str) -> Option<crate::ExtensionResult> {
    let display = truncate_chars(input.trim(), 48);
    let encoded = percent_encode(input.trim());
    let title = expand_template(&command.title, &display);
    let subtitle = command
        .subtitle
        .as_deref()
        .map(|subtitle| expand_template(subtitle, &display))
        .unwrap_or_else(|| match command.action {
            ManifestAction::OpenUrl { .. } => "Open link in your browser".to_owned(),
            ManifestAction::Copy { .. } => "Copy to your clipboard".to_owned(),
        });
    match &command.action {
        ManifestAction::OpenUrl { url } => {
            let url = url.replace("{query}", &encoded);
            if !is_valid_https_url(&url) {
                return None;
            }
            Some(crate::ExtensionResult {
                id: command.id.clone(),
                title,
                subtitle,
                badge: "open".to_owned(),
                detail: format!("Opens {url} in your browser."),
                target: url.clone(),
                swatch: None,
                section: None,
                action: crate::ExtensionAction::OpenUrl { url },
                secondary_actions: Vec::new(),
            })
        }
        ManifestAction::Copy { text } => {
            let text = text.replace("{query}", input.trim());
            Some(crate::ExtensionResult {
                id: command.id.clone(),
                title,
                subtitle,
                badge: "copy".to_owned(),
                detail: "Copies the text to your clipboard.".to_owned(),
                target: text.clone(),
                swatch: None,
                section: None,
                action: crate::ExtensionAction::Copy { text },
                secondary_actions: Vec::new(),
            })
        }
    }
}

/// Whether a manifest command matches the user's query.
pub fn command_matches(command: &ManifestCommand, input: &str) -> bool {
    let input = input.trim().to_ascii_lowercase();
    if input.is_empty() {
        return true;
    }
    if command.requires_query {
        return true;
    }
    let haystack = format!(
        "{} {} {} {} {}",
        command.id,
        command.title,
        command.subtitle.as_deref().unwrap_or_default(),
        command.keywords.join(" "),
        match &command.action {
            ManifestAction::OpenUrl { url } => url.as_str(),
            ManifestAction::Copy { text } => text.as_str(),
        }
    )
    .to_ascii_lowercase();
    input
        .split_whitespace()
        .all(|token| haystack.contains(token))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "schema_version": 1,
        "id": "wikipedia",
        "name": "Wikipedia",
        "version": "1.0.0",
        "description": "Search Wikipedia in your browser.",
        "author": "ansa",
        "icon": "link",
        "keywords": ["wiki"],
        "commands": [
            {
                "id": "search",
                "title": "Search Wikipedia for {query}",
                "subtitle": "Open Wikipedia search",
                "keywords": ["encyclopedia"],
                "requires_query": true,
                "action": { "type": "open_url", "url": "https://en.wikipedia.org/w/index.php?search={query}" }
            },
            {
                "id": "copy-link",
                "title": "Copy Wikipedia link for {query}",
                "action": { "type": "copy", "text": "https://en.wikipedia.org/wiki/Special:Search?search={query}" }
            }
        ]
    }"#;

    #[test]
    fn sample_manifest_parses_and_expands() {
        let manifest = ExtensionManifest::parse(SAMPLE).unwrap();
        assert_eq!(manifest.id, "wikipedia");
        assert_eq!(manifest.keywords, ["wiki"]);
        assert_eq!(
            manifest.permissions(),
            vec![
                ExtensionPermission::OpenLinks,
                ExtensionPermission::Clipboard
            ]
        );
        let search = expand_command(&manifest.commands[0], "Rust lang").unwrap();
        assert_eq!(search.title, "Search Wikipedia for Rust lang");
        assert_eq!(
            search.action,
            crate::ExtensionAction::OpenUrl {
                url: "https://en.wikipedia.org/w/index.php?search=Rust%20lang".to_owned()
            }
        );
        let copy = expand_command(&manifest.commands[1], "Rust lang").unwrap();
        assert_eq!(
            copy.action,
            crate::ExtensionAction::Copy {
                text: "https://en.wikipedia.org/wiki/Special:Search?search=Rust lang".to_owned()
            }
        );
        assert!(command_matches(&manifest.commands[1], "copy wiki"));
        assert!(!command_matches(&manifest.commands[1], "maps"));
    }

    #[test]
    fn rejects_reserved_ids_and_bad_schema() {
        let mut manifest = ExtensionManifest::parse(SAMPLE).unwrap();
        manifest.id = "manage".to_owned();
        assert!(manifest.validate().is_err());
        manifest.id = "wikipedia".to_owned();
        manifest.schema_version = 2;
        assert!(manifest.validate().is_err());
        manifest.schema_version = 1;
        manifest.name = "two\nlines".to_owned();
        assert!(manifest.validate().is_err());
    }

    #[test]
    fn rejects_non_https_and_unknown_actions() {
        let mut manifest = ExtensionManifest::parse(SAMPLE).unwrap();
        manifest.commands[0].action = ManifestAction::OpenUrl {
            url: "file:///etc/passwd?q={query}".to_owned(),
        };
        assert!(manifest.validate().is_err());
        manifest.commands[0].action = ManifestAction::OpenUrl {
            url: "javascript:alert({query})".to_owned(),
        };
        assert!(manifest.validate().is_err());
        manifest.commands[0].action = ManifestAction::OpenUrl {
            url: "https://example.com/a b".to_owned(),
        };
        assert!(manifest.validate().is_err());

        let raw = SAMPLE.replace("open_url", "run_command");
        assert!(ExtensionManifest::parse(&raw).is_err());
        let raw = SAMPLE.replace(
            r#""type": "open_url", "url": "https://en.wikipedia.org/w/index.php?search={query}""#,
            r#""type": "open_url", "url": "https://en.wikipedia.org/?search={query}", "program": "calc.exe""#,
        );
        assert!(ExtensionManifest::parse(&raw).is_err());
    }

    #[test]
    fn rejects_bad_templates_and_limits() {
        let mut manifest = ExtensionManifest::parse(SAMPLE).unwrap();
        manifest.commands[0].title = "Search {name}".to_owned();
        assert!(manifest.validate().is_err());
        manifest.commands[0].title = "Search {query}".to_owned();
        manifest.keywords = vec!["wiki".to_owned(), "wiki".to_owned()];
        assert!(manifest.validate().is_err());
        manifest.keywords = vec!["Bad Keyword".to_owned()];
        assert!(manifest.validate().is_err());
        manifest.keywords.clear();
        manifest.commands[0].id = "bad id".to_owned();
        assert!(manifest.validate().is_err());
    }
}
