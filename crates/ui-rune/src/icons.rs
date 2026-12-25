//! Keyline Icons interface glyphs rendered by Rune in the element's colour.

use rune::Icon as RuneIcon;

macro_rules! glyphs {
    ($($name:ident => ($file:literal, $const_name:ident)),+ $(,)?) => {
        #[allow(dead_code)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Icon { $($name),+ }

        impl Icon {
            pub(crate) const fn rune(self) -> &'static RuneIcon {
                match self { $(Self::$name => &$const_name),+ }
            }
        }

        $(pub(crate) const $const_name: RuneIcon =
            RuneIcon::svg($file, include_str!(concat!("../assets/icons/", $file, ".svg")));)+
    };
}

glyphs! {
    Search => ("search", SEARCH),
    Back => ("back", BACK),
    Right => ("right", RIGHT),
    App => ("app", APP),
    Settings => ("settings", SETTINGS),
    Refresh => ("refresh", REFRESH),
    Info => ("info", INFO),
    Link => ("link", LINK),
    Calculator => ("calculator", CALCULATOR),
    Copy => ("copy", COPY),
    Pin => ("pin", PIN),
    Open => ("open", OPEN),
    Warning => ("warning", WARNING),
    Doc => ("doc", DOC),
    Image => ("image", IMAGE),
    Clipboard => ("clipboard", CLIPBOARD),
    Layers => ("layers", LAYERS),
    ChevronDown => ("chevron-down", CHEVRON_DOWN),
    ChevronUp => ("chevron-up", CHEVRON_UP),
    Terminal => ("terminal", TERMINAL),
    Plus => ("plus", PLUS),
    Edit => ("edit", EDIT),
    Trash => ("trash", TRASH),
    Play => ("play", PLAY),
    Stop => ("stop", STOP),
    ClipboardList => ("clipboard-list", CLIPBOARD_LIST),
    ClipboardImage => ("clipboard-image", CLIPBOARD_IMAGE),
    ClipboardFile => ("clipboard-file", CLIPBOARD_FILE),
    Documents => ("documents", DOCUMENTS),
    Code => ("code", CODE),
    WindowLayout => ("window-layout", WINDOW_LAYOUT),
    WindowMinimize => ("window-minimize", WINDOW_MINIMIZE),
    WindowMaximize => ("window-maximize", WINDOW_MAXIMIZE),
    WindowRestore => ("window-restore", WINDOW_RESTORE),
    WindowDisplay => ("window-display", WINDOW_DISPLAY),
    WindowDisplayPrevious => ("window-display-previous", WINDOW_DISPLAY_PREVIOUS),
    WindowMove => ("window-move", WINDOW_MOVE),
    Close => ("window-close", CLOSE),
    Windows => ("windows", WINDOWS),
    CheckList => ("check-list", CHECK_LIST),
    Empty => ("empty", EMPTY),
    Glass => ("glass", GLASS),
    Theme => ("theme", THEME),
    Sparkles => ("sparkles", SPARKLES),
    Confetti => ("confetti", CONFETTI),
    Puzzle => ("puzzle", PUZZLE),
    Check => ("check", CHECK),
    Aperture => ("aperture", APERTURE),
    Camera => ("camera", CAMERA),
    Mirror => ("mirror", MIRROR),
    SwitchCamera => ("switch-camera", SWITCH_CAMERA),
    Folder => ("folder", FOLDER),
}
