use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowMode {
    Compact,
    #[default]
    Expanded,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraOpenAnimation {
    Minimal,
    #[default]
    Retro,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RootReset {
    #[default]
    Immediate,
    After15Seconds,
    After30Seconds,
    After60Seconds,
    Remember,
}

impl RootReset {
    pub fn is_due(self, hidden_for: Duration) -> bool {
        let seconds = match self {
            Self::Immediate => 0,
            Self::After15Seconds => 15,
            Self::After30Seconds => 30,
            Self::After60Seconds => 60,
            Self::Remember => return false,
        };
        hidden_for >= Duration::from_secs(seconds)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherPreferences {
    pub window_mode: WindowMode,
    pub compact_favorites: bool,
    pub expand_on_navigation: bool,
    pub show_favorites: bool,
    pub show_suggestions: bool,
    pub show_commands: bool,
    pub show_active_runs: bool,
    pub learn_usage: bool,
    pub reset: RootReset,
    pub camera_open_animation: CameraOpenAnimation,
    /// A single tap of the Windows key opens the launcher. Implemented with a
    /// low-level hook rather than `RegisterHotKey`, which cannot take the key.
    pub bare_win: bool,
}

impl Default for LauncherPreferences {
    fn default() -> Self {
        Self {
            window_mode: WindowMode::Expanded,
            compact_favorites: false,
            expand_on_navigation: true,
            show_favorites: true,
            show_suggestions: true,
            show_commands: true,
            show_active_runs: true,
            learn_usage: true,
            reset: RootReset::Immediate,
            camera_open_animation: CameraOpenAnimation::Retro,
            bare_win: true,
        }
    }
}

/// The ID includes the command kind's stable namespace. Order is the vector order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherHistory {
    pub favorites: Vec<String>,
    pub usage: BTreeMap<String, LauncherUse>,
    pub aliases: BTreeMap<String, String>,
    pub hotkeys: BTreeMap<String, String>,
    pub disabled_applications: std::collections::BTreeSet<String>,
    pub game_applications: std::collections::BTreeSet<String>,
    pub migrated_window_favorites: bool,
}

impl LauncherHistory {
    /// Toggles membership, appending a new favorite after the user's last one.
    pub fn toggle_favorite(&mut self, id: &str) -> bool {
        if self.favorites.iter().any(|favorite| favorite == id) {
            self.favorites.retain(|favorite| favorite != id);
            false
        } else {
            self.favorites.push(id.to_owned());
            true
        }
    }

    /// Moves an item relative to its nearest currently available neighbor.
    pub fn swap_favorites(&mut self, id: &str, neighbor: &str) -> bool {
        let index = |id| self.favorites.iter().position(|favorite| favorite == id);
        let (Some(source), Some(target)) = (index(id), index(neighbor)) else {
            return false;
        };
        self.favorites.swap(source, target);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LauncherUse {
    pub count: u32,
    pub last_used_hour: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_quick_bar_preferences_are_ignored_without_losing_other_settings() {
        let prefs: LauncherPreferences = serde_json::from_str(
            r#"{"quick_bar":false,"quick_bar_clipboard":false,"show_favorites":false,"window_mode":"compact"}"#,
        )
        .unwrap();
        assert!(!prefs.show_favorites);
        assert_eq!(prefs.window_mode, WindowMode::Compact);
        assert_eq!(prefs.camera_open_animation, CameraOpenAnimation::Retro);
        assert!(LauncherPreferences::default().show_favorites);
    }

    #[test]
    fn reset_policy_honors_the_dismissal_deadline() {
        for (mode, seconds) in [
            (RootReset::After15Seconds, 15),
            (RootReset::After30Seconds, 30),
            (RootReset::After60Seconds, 60),
        ] {
            assert!(!mode.is_due(Duration::from_secs(seconds - 1)));
            assert!(mode.is_due(Duration::from_secs(seconds)));
        }
        assert!(RootReset::Immediate.is_due(Duration::ZERO));
        assert!(!RootReset::Remember.is_due(Duration::MAX));
    }
}
