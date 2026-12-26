//! Keyline Icons interface glyphs rendered by Rune in the element's colour.
//!
//! Every role has a rounded stroke glyph for inline use and a matching rounded
//! filled glyph for the colored command tiles in [`crate::icon_tile`]. The
//! Open Camera aperture also has a Keyline two-tone glyph for its colored tile.

use rune::Icon as RuneIcon;

macro_rules! glyphs {
    ($($name:ident => ($file:literal, $stroke:ident, $fill:ident)),+ $(,)?) => {
        #[allow(dead_code)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Icon { $($name),+ }

        impl Icon {
            pub(crate) const fn rune(self) -> &'static RuneIcon {
                match self { $(Self::$name => &$stroke),+ }
            }

            pub(crate) const fn filled_rune(self) -> &'static RuneIcon {
                match self { $(Self::$name => &$fill),+ }
            }

            /// Two-tone Keyline variant where one exists for the colored tile.
            pub(crate) const fn two_tone_rune(self) -> Option<&'static RuneIcon> {
                match self {
                    Self::Aperture => Some(&APERTURE_TWO_TONE),
                    _ => None,
                }
            }
        }

        $(pub(crate) const $stroke: RuneIcon =
            RuneIcon::svg($file, include_str!(concat!("../assets/icons/", $file, ".svg")));)+

        $(pub(crate) const $fill: RuneIcon =
            RuneIcon::svg(concat!($file, "-fill"), include_str!(concat!("../assets/icons/fill/", $file, ".svg")));)+
    };
}

pub(crate) const APERTURE_TWO_TONE: RuneIcon = RuneIcon::svg(
    "aperture-two-tone",
    include_str!("../assets/icons/two-tone/aperture.svg"),
);

glyphs! {
    Search => ("search", SEARCH, SEARCH_FILL),
    Back => ("back", BACK, BACK_FILL),
    Right => ("right", RIGHT, RIGHT_FILL),
    App => ("app", APP, APP_FILL),
    Settings => ("settings", SETTINGS, SETTINGS_FILL),
    Refresh => ("refresh", REFRESH, REFRESH_FILL),
    Info => ("info", INFO, INFO_FILL),
    Link => ("link", LINK, LINK_FILL),
    Calculator => ("calculator", CALCULATOR, CALCULATOR_FILL),
    Copy => ("copy", COPY, COPY_FILL),
    Pin => ("pin", PIN, PIN_FILL),
    Open => ("open", OPEN, OPEN_FILL),
    Warning => ("warning", WARNING, WARNING_FILL),
    Doc => ("doc", DOC, DOC_FILL),
    Image => ("image", IMAGE, IMAGE_FILL),
    Clipboard => ("clipboard", CLIPBOARD, CLIPBOARD_FILL),
    Layers => ("layers", LAYERS, LAYERS_FILL),
    ChevronDown => ("chevron-down", CHEVRON_DOWN, CHEVRON_DOWN_FILL),
    ChevronUp => ("chevron-up", CHEVRON_UP, CHEVRON_UP_FILL),
    Terminal => ("terminal", TERMINAL, TERMINAL_FILL),
    Plus => ("plus", PLUS, PLUS_FILL),
    Edit => ("edit", EDIT, EDIT_FILL),
    Trash => ("trash", TRASH, TRASH_FILL),
    Play => ("play", PLAY, PLAY_FILL),
    Stop => ("stop", STOP, STOP_FILL),
    ClipboardList => ("clipboard-list", CLIPBOARD_LIST, CLIPBOARD_LIST_FILL),
    ClipboardImage => ("clipboard-image", CLIPBOARD_IMAGE, CLIPBOARD_IMAGE_FILL),
    ClipboardFile => ("clipboard-file", CLIPBOARD_FILE, CLIPBOARD_FILE_FILL),
    Documents => ("documents", DOCUMENTS, DOCUMENTS_FILL),
    Code => ("code", CODE, CODE_FILL),
    WindowLayout => ("window-layout", WINDOW_LAYOUT, WINDOW_LAYOUT_FILL),
    WindowMinimize => ("window-minimize", WINDOW_MINIMIZE, WINDOW_MINIMIZE_FILL),
    WindowMaximize => ("window-maximize", WINDOW_MAXIMIZE, WINDOW_MAXIMIZE_FILL),
    WindowRestore => ("window-restore", WINDOW_RESTORE, WINDOW_RESTORE_FILL),
    WindowDisplay => ("window-display", WINDOW_DISPLAY, WINDOW_DISPLAY_FILL),
    WindowDisplayPrevious => ("window-display-previous", WINDOW_DISPLAY_PREVIOUS, WINDOW_DISPLAY_PREVIOUS_FILL),
    WindowMove => ("window-move", WINDOW_MOVE, WINDOW_MOVE_FILL),
    Close => ("window-close", CLOSE, CLOSE_FILL),
    Windows => ("windows", WINDOWS, WINDOWS_FILL),
    CheckList => ("check-list", CHECK_LIST, CHECK_LIST_FILL),
    Empty => ("empty", EMPTY, EMPTY_FILL),
    Glass => ("glass", GLASS, GLASS_FILL),
    Theme => ("theme", THEME, THEME_FILL),
    Sparkles => ("sparkles", SPARKLES, SPARKLES_FILL),
    Confetti => ("confetti", CONFETTI, CONFETTI_FILL),
    Puzzle => ("puzzle", PUZZLE, PUZZLE_FILL),
    Check => ("check", CHECK, CHECK_FILL),
    Aperture => ("aperture", APERTURE, APERTURE_FILL),
    Camera => ("camera", CAMERA, CAMERA_FILL),
    Mirror => ("mirror", MIRROR, MIRROR_FILL),
    SwitchCamera => ("switch-camera", SWITCH_CAMERA, SWITCH_CAMERA_FILL),
    Folder => ("folder", FOLDER, FOLDER_FILL),
}
