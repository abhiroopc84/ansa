//! The Ansa GPUI desktop shell.
//!
//! Phase 0 splits the former single-file Launcher into owned surfaces:
//!
//! * `shell` — window lifecycle, focus, appearance and the root render tree.
//! * `input` — text changes, IME gating and emoji mode.
//! * `navigation` — selection, actions, Escape and Tab movement.
//! * `dispatch` — command-to-handler routing and execution.
//! * `views` — one module per future feature surface.

use ansa_core::{
    Engine,
    action_panel::{ActionEntry, ActionId, ActionPanel, PanelTarget},
    query::{QueryRoute, route_query},
};
use ansa_domain::{BuiltinCommand, Command, CommandId, CommandKind};
use ansa_platform_api::{AppEntry, LaunchOutcome, Platform};
use ansa_ui_components::{Changed, EditRejected, TextInput, install_keybindings};
#[cfg(feature = "upstream-candidate")]
use gpui::Role;
use gpui::{
    App, Application, Bounds, ClipboardItem, Context, Entity, FocusHandle, Focusable, KeyBinding,
    ScrollStrategy, SharedString, Subscription, UniformListScrollHandle, Window,
    WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, actions, div, prelude::*,
    px, size, uniform_list,
};
use std::path::PathBuf;

use launcher_view::{control, icon_control};
use visual::{Icon, Palette, icon};

#[cfg(windows)]
mod bare_win;
#[cfg(any(not(windows), test))]
mod catalog_dispatch;
mod clipboard_hotkeys;
mod clipboard_surface;
mod collection_editor;
mod collection_surface;
mod compat;
mod component_theme;
mod daily;
mod demo;
mod design;
mod dispatch;
mod feature_mode;
mod home;
mod input;
mod item_hotkeys;
mod launcher_shadow;
mod launcher_view;
mod link_preview;
mod navigation;
mod recorder;
mod result_groups;
mod result_presentation;
mod script_surface;
mod settings_surface;
mod setup_surface;
mod shell;
mod shell_view;
mod snippet_surface;
mod summon;
mod surface_actions;
mod views;
mod visual;

pub(crate) use input::copy_status;
pub(crate) use navigation::action_slug;
pub(crate) use shell::Launcher;
pub use shell::{run, run_with_application};

/// Borrow the launching terminal's console when the process was started from
/// one.
///
/// The desktop binary is a GUI-subsystem application so that launching it from
/// the installer or Explorer never opens a terminal; this restores console
/// output for a shell launch without ever allocating a console window.
pub fn attach_console() {
    #[cfg(windows)]
    ansa_platform_windows::attach_parent_console();
}

/// The released product version, read from the repository's `VERSION` file.
///
/// `VERSION` is the single source for release artifact names and the Windows
/// version resource; embedding it here keeps the About surface from drifting
/// away from the binary the user is holding. `scripts/release/version.py`
/// proves it agrees with the Cargo workspace.
pub const RELEASE_VERSION: &str = include_str!("../../../VERSION");

/// Trimmed release version, for display.
pub fn release_version() -> &'static str {
    RELEASE_VERSION.trim()
}

/// The About surface's text.
///
/// Every line is a claim this build can keep: the version is the embedded one,
/// the links point at the public repository, and the boundary paragraph names
/// what is not verified instead of promising it. The links are plain text
/// because the details pane renders text; making them activatable is tracked as
/// a follow-up, not claimed here.
pub fn about_text() -> String {
    format!(
        "ansa {version}\n\n\
         A little less friction. A little more flow.\n\n\
         A free, open-source, local-first keyboard launcher for Windows. Rust core, \
         native renderer, no webview, no account and no query telemetry.\n\n\
         Apache-2.0 · GPUI 0.3.0 + GPUI Kit 1.0.0 · Windows 11 x64\n\n\
         Project        https://github.com/ansalabs/ansa\n\
         Documentation  https://github.com/ansalabs/ansa/tree/main/docs\n\
         Report an issue  https://github.com/ansalabs/ansa/issues/new/choose\n\
         Releases       https://github.com/ansalabs/ansa/releases\n\
         Privacy        https://github.com/ansalabs/ansa/blob/main/PRIVACY.md\n\
         License        https://github.com/ansalabs/ansa/blob/main/LICENSE\n\
         Third-party notices  https://github.com/ansalabs/ansa/blob/main/THIRD_PARTY_NOTICES.md\n\n\
         {status}\n\n\
         This build is an alpha: not code-signed, no auto-update, and no screen-reader, \
         physical-IME or macOS/Linux acceptance yet. See the known limitations page before \
         relying on it for anything important.",
        version = release_version(),
        status = crate::views::scaffold_status()
    )
}

#[cfg(feature = "upstream-candidate")]
mod live_status;
#[cfg(not(windows))]
mod native_host;

actions!(
    ansa,
    [
        Next,
        Previous,
        PageDown,
        PageUp,
        First,
        Last,
        Execute,
        SaveCollection,
        BrowsePath,
        RemoveTag,
        Actions,
        Escape,
        Quit,
        CopyTarget,
        TabNext,
        TabPrevious,
        SetupActivate,
        ToggleGlass,
        ToggleTheme,
        ToggleHome,
        QuickEverything,
        QuickClipboard,
        QuickCalculator,
        QuickSnippets,
        QuickScripts,
        QuickWindows,
        OpenSettings,
        ActSlot1,
        ActSlot2,
        ActSlot3,
        ActSlot4,
        PinSlot1,
        PinSlot2,
        PinSlot3,
        PinSlot4,
        PinSlot5,
        PinSlot6,
        PinSlot7,
        PinSlot8,
        PinSlot9,
        SettingsNext,
        SettingsPrevious,
        SettingsActivate,
        SettingsBack
    ]
);

#[cfg(debug_assertions)]
mod smoke;
#[cfg(windows)]
mod window_editor;
mod window_surface;

#[cfg(test)]
mod tests {
    use super::{about_text, release_version};

    #[test]
    fn the_release_version_is_a_semantic_version() {
        let version = release_version();
        assert!(!version.is_empty());
        assert!(
            version.starts_with(|c: char| c.is_ascii_digit()),
            "version must start with a digit: {version}"
        );
        assert!(!version.contains(char::is_whitespace));
        let core = version.split(['-', '+']).next().unwrap_or(version);
        assert_eq!(
            core.matches('.').count(),
            2,
            "the numeric core must be major.minor.patch: {version}"
        );
        for part in core.split('.') {
            assert!(
                part.parse::<u32>().is_ok(),
                "core component is not numeric: {part} in {version}"
            );
        }
    }

    #[test]
    fn the_about_surface_reports_the_real_version_and_repository() {
        let text = about_text();
        assert!(
            text.starts_with(&format!("ansa {}", release_version())),
            "the heading carries the embedded version: {text}"
        );
        assert!(text.contains("https://github.com/ansalabs/ansa"));
        assert!(text.contains("Apache-2.0"));
        // The old foundation-prototype copy must not come back.
        assert!(!text.contains("Foundation prototype"));
        assert!(!text.contains("0.1.0\n"));
    }
}
