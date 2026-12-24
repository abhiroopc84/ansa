//! Platform-native labels for in-app key hints.
//!
//! In-app shortcuts accept either Ctrl or Command as the primary modifier, so
//! the hint follows the platform's native convention: Command symbols on
//! macOS and Ctrl/Alt words on Windows and Linux. Global shortcuts keep using
//! `HotkeyBinding::display` because those are registered as physical keys.

pub(crate) const fn is_mac() -> bool {
    cfg!(target_os = "macos")
}

pub(crate) const fn is_windows() -> bool {
    cfg!(windows)
}

/// Primary in-app action modifier shown in keycaps.
pub(crate) const fn primary_modifier() -> &'static str {
    if is_mac() { "⌘" } else { "Ctrl" }
}

/// Alternate in-app modifier shown in keycaps.
pub(crate) const fn alt_modifier() -> &'static str {
    if is_mac() { "⌥" } else { "Alt" }
}

/// Confirm/primary-action key label.
pub(crate) const fn enter_key() -> &'static str {
    if is_mac() { "↵" } else { "Enter" }
}

/// Keycaps for the Actions popup shortcut.
pub(crate) const fn action_keycaps() -> [&'static str; 2] {
    if is_mac() {
        ["⌘", "K"]
    } else {
        ["Ctrl", "K"]
    }
}

/// Formats a portable in-app shortcut (`Ctrl+K`, `Ctrl F`, `Alt+Up`) for the
/// current platform. Non-macOS platforms keep the existing compact spelling.
pub(crate) fn shortcut_label(shortcut: &str) -> String {
    if !is_mac() {
        return shortcut.to_owned();
    }
    let mut out = String::new();
    for token in shortcut
        .split(|ch: char| ch == '+' || ch.is_whitespace())
        .filter(|token| !token.is_empty())
    {
        match token.to_ascii_lowercase().as_str() {
            "ctrl" | "control" | "cmd" | "command" | "super" | "meta" => out.push('⌘'),
            "alt" | "option" => out.push('⌥'),
            "shift" => out.push('⇧'),
            "enter" | "return" => out.push('↵'),
            "up" => out.push('↑'),
            "down" => out.push('↓'),
            "left" => out.push('←'),
            "right" => out.push('→'),
            "space" => out.push_str("Space"),
            _ => out.push_str(token),
        }
    }
    out
}

/// Formats one stored hotkey-recorder token for native display. The stored
/// token remains the portable canonical spelling (`Ctrl+Alt+Shift+Super`).
pub(crate) fn hotkey_token_label(token: &str) -> String {
    let token = token.trim();
    let lower = token.to_ascii_lowercase();
    let mapped = if is_mac() {
        match lower.as_str() {
            "ctrl" | "control" => "Control",
            "lctrl" | "lcontrol" => "L Control",
            "rctrl" | "rcontrol" => "R Control",
            "alt" | "option" => "Option",
            "lalt" | "loption" => "L Option",
            "ralt" | "roption" => "R Option",
            "shift" => "Shift",
            "lshift" => "L Shift",
            "rshift" => "R Shift",
            "super" | "cmd" | "command" => "Command",
            "lsuper" | "lcmd" | "lcommand" => "L Command",
            "rsuper" | "rcmd" | "rcommand" => "R Command",
            "enter" | "return" => "Return",
            "backspace" => "Delete",
            "delete" => "Forward Delete",
            _ => return token.to_owned(),
        }
    } else if is_windows() {
        match lower.as_str() {
            "super" | "win" | "cmd" | "command" => "Win",
            "lsuper" | "lwin" | "lcmd" | "lcommand" => "L Win",
            "rsuper" | "rwin" | "rcmd" | "rcommand" => "R Win",
            "enter" | "return" => "Enter",
            "ctrl" | "control" => "Ctrl",
            _ => return token.to_owned(),
        }
    } else {
        match lower.as_str() {
            "enter" | "return" => "Enter",
            "super" | "cmd" | "command" => "Super",
            _ => return token.to_owned(),
        }
    };
    mapped.to_owned()
}

/// Native modifier name for the recorder's held-modifier preview.
pub(crate) fn hotkey_modifier_name(family: &str) -> &'static str {
    if is_mac() {
        match family {
            "ctrl" => "Control",
            "alt" => "Option",
            "shift" => "Shift",
            "super" => "Command",
            _ => "",
        }
    } else if is_windows() {
        match family {
            "ctrl" => "Ctrl",
            "alt" => "Alt",
            "shift" => "Shift",
            "super" => "Win",
            _ => "",
        }
    } else {
        match family {
            "ctrl" => "Ctrl",
            "alt" => "Alt",
            "shift" => "Shift",
            "super" => "Super",
            _ => "",
        }
    }
}

/// Shown under the hotkey recorder keycaps.
pub(crate) fn hotkey_cycle_hint() -> &'static str {
    if is_mac() {
        "Click modifier keycaps to cycle Control → L Control → R Control, Option, Shift and Command."
    } else if is_windows() {
        "Click modifier keycaps to cycle Ctrl → L Ctrl → R Ctrl, Alt, Shift and Win."
    } else {
        "Click modifier keycaps to cycle Ctrl → L Ctrl → R Ctrl, Alt, Shift and Super."
    }
}

/// Placeholder example for custom global shortcuts.
pub(crate) const fn example_shortcut() -> &'static str {
    if is_mac() {
        "Control+Option+G"
    } else {
        "Ctrl+Alt+G"
    }
}

/// Native hint for opening Settings from the launcher.
pub(crate) fn open_settings_hint() -> String {
    if is_mac() {
        "Press ⌘, to open Settings or type to search.".to_owned()
    } else {
        "Press Ctrl+, to open Settings or type to search.".to_owned()
    }
}

/// Display name for the platform in About copy.
pub(crate) const fn platform_name() -> &'static str {
    if is_mac() {
        "macOS"
    } else if is_windows() {
        "Windows"
    } else {
        "Linux"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_hint_labels_follow_the_platform() {
        if is_mac() {
            assert_eq!(primary_modifier(), "⌘");
            assert_eq!(alt_modifier(), "⌥");
            assert_eq!(enter_key(), "↵");
            assert_eq!(action_keycaps(), ["⌘", "K"]);
            assert_eq!(shortcut_label("Ctrl K"), "⌘K");
            assert_eq!(hotkey_token_label("Ctrl"), "Control");
            assert_eq!(hotkey_token_label("Alt"), "Option");
            assert_eq!(hotkey_token_label("Super"), "Command");
        } else {
            assert_eq!(primary_modifier(), "Ctrl");
            assert_eq!(alt_modifier(), "Alt");
            assert_eq!(enter_key(), "Enter");
            assert_eq!(action_keycaps(), ["Ctrl", "K"]);
            assert_eq!(shortcut_label("Ctrl K"), "Ctrl K");
            if is_windows() {
                assert_eq!(hotkey_token_label("Super"), "Win");
            } else {
                assert_eq!(hotkey_token_label("Super"), "Super");
            }
        }
    }
}
