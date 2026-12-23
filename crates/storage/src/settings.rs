//! Revisioned, validated settings.

use ansa_domain::{ClipboardActivationAction, RetentionPreset};
use serde::{Deserialize, Serialize};

use crate::error::StorageError;
use crate::{LauncherHistory, LauncherPreferences};

/// Maximum excluded applications stored.
pub const MAX_EXCLUDED_APPLICATIONS: usize = 64;
/// Maximum characters in an application identifier or display name.
pub const MAX_APPLICATION_CHARS: usize = 128;

/// Sensible default clipboard exclusions: password managers and credential
/// vaults whose copied secrets should never enter clipboard history.
#[must_use]
pub fn default_excluded_applications() -> Vec<ExcludedApplication> {
    const DEFAULTS: &[(&str, &str)] = &[
        ("1Password", "1Password"),
        ("Bitwarden", "Bitwarden"),
        ("KeePass", "KeePass"),
        ("KeePassXC", "KeePassXC"),
        ("Dashlane", "Dashlane"),
        ("LastPass", "LastPass"),
        ("NordPass", "NordPass"),
        ("Keeper", "Keeper"),
        ("Enpass", "Enpass"),
        ("RoboForm", "RoboForm"),
        ("ProtonPass", "Proton Pass"),
        ("Keychain Access", "Keychain Access"),
        ("com.apple.keychainaccess", "Keychain Access"),
        ("org.keepassxc.KeePassXC", "KeePassXC"),
    ];
    DEFAULTS
        .iter()
        .map(|(id, name)| ExcludedApplication {
            id: (*id).to_owned(),
            name: (*name).to_owned(),
        })
        .collect()
}

/// A user-excluded application: stable process/bundle identifier plus a
/// human-readable display name for settings UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExcludedApplication {
    /// Stable application/process identifier used for capture filtering.
    pub id: String,
    /// Human-readable display name.
    pub name: String,
}

/// Appearance preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the operating system.
    System,
    /// Force the light palette.
    Light,
    /// Force the dark palette.
    Dark,
}

/// How the launcher window should behave when invoked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchMode {
    /// Toggle visibility.
    Toggle,
    /// Show and focus without toggling.
    Show,
}

/// Known preference keys. Unknown keys are rejected instead of silently
/// persisted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingKey {
    /// Global activation shortcut, e.g. `Ctrl+Space`.
    Hotkey,
    /// Prefix used for command aliases.
    AliasPrefix,
    /// Appearance selection.
    Theme,
    /// Window invocation behaviour.
    LaunchMode,
    /// Maximum number of rendered results.
    MaximumResults,
    /// Whether clipboard capture is paused.
    ClipboardPaused,
    /// Whether clipboard private mode is enabled.
    ClipboardPrivate,
    LauncherPreferences,
    LauncherHistory,
    /// Master switch for clipboard history capture.
    ClipboardEnabled,
    /// Global shortcut to open clipboard history.
    ClipboardHistoryShortcut,
    /// Shortcut to activate sequential clipboard paste.
    ClipboardSequentialShortcut,
    /// Default activation action for a clipboard entry.
    ClipboardDefaultAction,
    /// Calendar-aware clipboard retention preset.
    ClipboardRetention,
    /// Applications excluded from clipboard capture.
    ClipboardExcludedApps,
    /// Whether local OCR is enabled for captured images/PDFs.
    ClipboardOcrEnabled,
}

impl SettingKey {
    /// Every supported key, useful for diagnostics and tests.
    pub const ALL: [Self; 16] = [
        Self::Hotkey,
        Self::AliasPrefix,
        Self::Theme,
        Self::LaunchMode,
        Self::MaximumResults,
        Self::ClipboardPaused,
        Self::ClipboardPrivate,
        Self::LauncherPreferences,
        Self::LauncherHistory,
        Self::ClipboardEnabled,
        Self::ClipboardHistoryShortcut,
        Self::ClipboardSequentialShortcut,
        Self::ClipboardDefaultAction,
        Self::ClipboardRetention,
        Self::ClipboardExcludedApps,
        Self::ClipboardOcrEnabled,
    ];

    /// Stable database key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hotkey => "hotkey",
            Self::AliasPrefix => "alias_prefix",
            Self::Theme => "theme",
            Self::LaunchMode => "launch_mode",
            Self::MaximumResults => "maximum_results",
            Self::ClipboardPaused => "clipboard_paused",
            Self::ClipboardPrivate => "clipboard_private",
            Self::LauncherPreferences => "launcher_preferences",
            Self::LauncherHistory => "launcher_history",
            Self::ClipboardEnabled => "clipboard_enabled",
            Self::ClipboardHistoryShortcut => "clipboard_history_shortcut",
            Self::ClipboardSequentialShortcut => "clipboard_sequential_shortcut",
            Self::ClipboardDefaultAction => "clipboard_default_action",
            Self::ClipboardRetention => "clipboard_retention",
            Self::ClipboardExcludedApps => "clipboard_excluded_apps",
            Self::ClipboardOcrEnabled => "clipboard_ocr_enabled",
        }
    }

    /// Parse a stable database key.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.as_str() == value)
    }

    /// Whether this setting is excluded from database backups.
    ///
    /// Machine-local/session preferences and the OCR engine opt-in are not
    /// backed up or restored: pause, private mode and OCR availability are
    /// properties of this device/session, matching the clipboard privacy
    /// policy. User-facing clipboard preferences remain backed up.
    #[must_use]
    pub const fn excluded_from_backup(self) -> bool {
        matches!(
            self,
            Self::ClipboardPaused | Self::ClipboardPrivate | Self::ClipboardOcrEnabled
        )
    }

    /// The safe default used when a stored value is missing, corrupt or
    /// invalid.
    #[must_use]
    pub fn default_value(self) -> SettingValue {
        match self {
            Self::Hotkey => SettingValue::Hotkey("Ctrl+Space".to_owned()),
            Self::AliasPrefix => SettingValue::AliasPrefix("go".to_owned()),
            Self::Theme => SettingValue::Theme(Theme::System),
            Self::LaunchMode => SettingValue::LaunchMode(LaunchMode::Toggle),
            Self::MaximumResults => SettingValue::MaximumResults(50),
            Self::ClipboardPaused | Self::ClipboardPrivate | Self::ClipboardOcrEnabled => {
                SettingValue::Bool(false)
            }
            Self::ClipboardEnabled => SettingValue::Bool(true),
            Self::ClipboardHistoryShortcut => SettingValue::Hotkey("Ctrl+Shift+V".to_owned()),
            Self::ClipboardSequentialShortcut => {
                SettingValue::Hotkey("Ctrl+Shift+Alt+V".to_owned())
            }
            Self::ClipboardDefaultAction => {
                SettingValue::ClipboardActivation(ClipboardActivationAction::Paste)
            }
            Self::ClipboardRetention => SettingValue::ClipboardRetention(RetentionPreset::OneWeek),
            Self::ClipboardExcludedApps => {
                SettingValue::ClipboardExcludedApps(default_excluded_applications())
            }
            Self::LauncherPreferences => {
                SettingValue::LauncherPreferences(LauncherPreferences::default())
            }
            Self::LauncherHistory => SettingValue::LauncherHistory(LauncherHistory::default()),
        }
    }

    /// Validate that `value` belongs to this key and satisfies its grammar.
    pub fn validate_value(self, value: &SettingValue) -> Result<(), StorageError> {
        match (self, value) {
            (
                Self::Hotkey | Self::ClipboardHistoryShortcut | Self::ClipboardSequentialShortcut,
                SettingValue::Hotkey(text),
            ) => validate_hotkey(text),
            (Self::AliasPrefix, SettingValue::AliasPrefix(text)) => validate_alias(text),
            (Self::Theme, SettingValue::Theme(_)) => Ok(()),
            (Self::LaunchMode, SettingValue::LaunchMode(_)) => Ok(()),
            (
                Self::ClipboardPaused
                | Self::ClipboardPrivate
                | Self::ClipboardEnabled
                | Self::ClipboardOcrEnabled,
                SettingValue::Bool(_),
            ) => Ok(()),
            (Self::LauncherPreferences, SettingValue::LauncherPreferences(_))
            | (Self::LauncherHistory, SettingValue::LauncherHistory(_)) => Ok(()),
            (Self::ClipboardDefaultAction, SettingValue::ClipboardActivation(_)) => Ok(()),
            (Self::ClipboardRetention, SettingValue::ClipboardRetention(_)) => Ok(()),
            (Self::ClipboardExcludedApps, SettingValue::ClipboardExcludedApps(apps)) => {
                validate_excluded_apps(apps)
            }
            (Self::MaximumResults, SettingValue::MaximumResults(limit)) => {
                if (1..=500).contains(limit) {
                    Ok(())
                } else {
                    Err(StorageError::InvalidSetting {
                        key: self.as_str(),
                        reason: "must be between 1 and 500".to_owned(),
                    })
                }
            }
            (_, _) => Err(StorageError::InvalidSetting {
                key: self.as_str(),
                reason: "value type does not match the setting key".to_owned(),
            }),
        }
    }
}

/// A typed setting value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum SettingValue {
    /// Activation shortcut.
    Hotkey(String),
    /// Command alias prefix.
    AliasPrefix(String),
    /// Appearance.
    Theme(Theme),
    /// Invocation behaviour.
    LaunchMode(LaunchMode),
    /// Bounded result count.
    MaximumResults(u32),
    /// Boolean feature preference.
    Bool(bool),
    LauncherPreferences(LauncherPreferences),
    LauncherHistory(LauncherHistory),
    /// Default clipboard activation action.
    ClipboardActivation(ClipboardActivationAction),
    /// Clipboard retention preset.
    ClipboardRetention(RetentionPreset),
    /// Excluded clipboard applications.
    ClipboardExcludedApps(Vec<ExcludedApplication>),
}

/// Result of reading a setting.
#[derive(Debug)]
pub struct SettingSnapshot {
    /// Logical key.
    pub key: SettingKey,
    /// Parsed value, or the safe default when `diagnostic` is set.
    pub value: SettingValue,
    /// Stored revision, present whenever a row exists.
    pub revision: Option<u64>,
    /// Last update time, present whenever a row exists.
    pub updated_at: Option<i64>,
    /// Present when the stored row could not be used. The row is never
    /// modified by a read.
    pub diagnostic: Option<StorageError>,
}

pub(crate) fn encode_value(key: SettingKey, value: &SettingValue) -> Result<String, StorageError> {
    key.validate_value(value)?;
    serde_json::to_string(value).map_err(|err| StorageError::InvalidSetting {
        key: key.as_str(),
        reason: err.to_string(),
    })
}

pub(crate) fn decode_value(key: SettingKey, json: &str) -> Result<SettingValue, StorageError> {
    let value: SettingValue = serde_json::from_str(json)
        .map_err(|_| StorageError::InvalidStoredValue { key: key.as_str() })?;
    key.validate_value(&value)
        .map_err(|_| StorageError::InvalidStoredValue { key: key.as_str() })?;
    Ok(value)
}

fn validate_excluded_apps(apps: &[ExcludedApplication]) -> Result<(), StorageError> {
    if apps.len() > MAX_EXCLUDED_APPLICATIONS {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::ClipboardExcludedApps.as_str(),
            reason: format!(
                "at most {MAX_EXCLUDED_APPLICATIONS} excluded applications are supported"
            ),
        });
    }
    let mut seen = Vec::with_capacity(apps.len());
    for app in apps {
        let id = app.id.trim();
        let name = app.name.trim();
        if id.is_empty() || name.is_empty() {
            return Err(StorageError::InvalidSetting {
                key: SettingKey::ClipboardExcludedApps.as_str(),
                reason: "application identifier and name must not be empty".to_owned(),
            });
        }
        if id.chars().count() > MAX_APPLICATION_CHARS
            || name.chars().count() > MAX_APPLICATION_CHARS
        {
            return Err(StorageError::InvalidSetting {
                key: SettingKey::ClipboardExcludedApps.as_str(),
                reason: format!(
                    "application entries must be at most {MAX_APPLICATION_CHARS} characters"
                ),
            });
        }
        if id.chars().any(char::is_control) || name.chars().any(char::is_control) {
            return Err(StorageError::InvalidSetting {
                key: SettingKey::ClipboardExcludedApps.as_str(),
                reason: "application entries must not contain control characters".to_owned(),
            });
        }
        if seen
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(id))
        {
            return Err(StorageError::InvalidSetting {
                key: SettingKey::ClipboardExcludedApps.as_str(),
                reason: "duplicate excluded application identifier".to_owned(),
            });
        }
        seen.push(id.to_owned());
    }
    Ok(())
}

fn validate_alias(value: &str) -> Result<(), StorageError> {
    let length = value.len();
    if !(1..=32).contains(&length) {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::AliasPrefix.as_str(),
            reason: "alias must be 1..=32 bytes".to_owned(),
        });
    }
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::AliasPrefix.as_str(),
            reason: "alias must not be empty".to_owned(),
        });
    };
    if !first.is_ascii_alphanumeric() {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::AliasPrefix.as_str(),
            reason: "alias must start with an ASCII letter or digit".to_owned(),
        });
    }
    if chars.any(|ch| !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))) {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::AliasPrefix.as_str(),
            reason: "alias may only contain ASCII letters, digits, '.', '_' and '-'".to_owned(),
        });
    }
    Ok(())
}

fn validate_hotkey(value: &str) -> Result<(), StorageError> {
    if value.is_empty() || value.len() > 64 {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::Hotkey.as_str(),
            reason: "hotkey must be 1..=64 bytes".to_owned(),
        });
    }
    if value.chars().any(char::is_control) {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::Hotkey.as_str(),
            reason: "hotkey must not contain control characters".to_owned(),
        });
    }

    let parts: Vec<&str> = value.split('+').collect();
    if parts.len() < 2 || parts.len() > 5 {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::Hotkey.as_str(),
            reason: "hotkey must have one to four modifiers plus a key".to_owned(),
        });
    }
    if parts.iter().any(|part| part.is_empty()) {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::Hotkey.as_str(),
            reason: "hotkey contains an empty component".to_owned(),
        });
    }

    let (key, modifiers) = parts
        .split_last()
        .ok_or_else(|| StorageError::InvalidSetting {
            key: SettingKey::Hotkey.as_str(),
            reason: "hotkey is empty".to_owned(),
        })?;
    let mut seen = Vec::with_capacity(modifiers.len());
    for modifier in modifiers {
        let Some(normalized) = normalize_modifier(modifier) else {
            return Err(StorageError::InvalidSetting {
                key: SettingKey::Hotkey.as_str(),
                reason: "every component before the key must be a modifier".to_owned(),
            });
        };
        if seen.contains(&normalized) {
            return Err(StorageError::InvalidSetting {
                key: SettingKey::Hotkey.as_str(),
                reason: "hotkey contains a duplicate modifier".to_owned(),
            });
        }
        seen.push(normalized);
    }
    if seen.is_empty() {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::Hotkey.as_str(),
            reason: "hotkey needs at least one modifier".to_owned(),
        });
    }
    if !is_valid_key(key) {
        return Err(StorageError::InvalidSetting {
            key: SettingKey::Hotkey.as_str(),
            reason: "hotkey key component is not recognised".to_owned(),
        });
    }
    Ok(())
}

fn normalize_modifier(value: &str) -> Option<&'static str> {
    let compact: String = value
        .chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '_' && *ch != '-')
        .flat_map(char::to_lowercase)
        .collect();
    let name = compact
        .strip_prefix("left")
        .or_else(|| compact.strip_prefix("right"))
        .or_else(|| compact.strip_prefix('l'))
        .or_else(|| compact.strip_prefix('r'))
        .unwrap_or(compact.as_str());
    match name {
        "ctrl" | "control" => Some("ctrl"),
        "shift" => Some("shift"),
        "alt" | "option" => Some("alt"),
        "super" | "meta" | "cmd" | "command" | "win" | "windows" => Some("super"),
        _ => None,
    }
}

fn is_valid_key(value: &str) -> bool {
    if value.chars().count() == 1 {
        return value
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphanumeric());
    }
    let lower = value.to_ascii_lowercase();
    if let Some(digits) = lower.strip_prefix('f')
        && let Ok(number) = digits.parse::<u8>()
    {
        return (1..=24).contains(&number);
    }
    matches!(
        lower.as_str(),
        "space"
            | "enter"
            | "return"
            | "esc"
            | "escape"
            | "tab"
            | "backspace"
            | "delete"
            | "insert"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "up"
            | "down"
            | "left"
            | "right"
    )
}
