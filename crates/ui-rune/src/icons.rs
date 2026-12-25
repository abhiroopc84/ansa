//! Bundled interface glyphs. File glyphs are the original SVG bodies rendered
//! by Rune's SVG icon pipeline; a small set of inline glyphs keeps newer
//! surfaces self-contained without adding asset files.

use rune::Icon as RuneIcon;

macro_rules! glyphs {
    (
        files { $($name:ident => ($file:literal, $const_name:ident)),+ $(,)? }
        inline { $($inline:ident => ($svg_name:literal, $inline_const:ident, $body:literal)),+ $(,)? }
    ) => {
        #[allow(dead_code)]
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Icon { $($name,)+ $($inline,)+ }

        impl Icon {
            pub(crate) const fn rune(self) -> &'static RuneIcon {
                match self {
                    $(Self::$name => &$const_name,)+
                    $(Self::$inline => &$inline_const,)+
                }
            }
        }

        $(pub(crate) const $const_name: RuneIcon =
            RuneIcon::svg($file, include_str!(concat!("../assets/icons/", $file, ".svg")));)+
        $(pub(crate) const $inline_const: RuneIcon = RuneIcon::svg($svg_name, $body);)+
    };
}

glyphs! {
    files {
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
        WindowClose => ("window-close", WINDOW_CLOSE),
        Windows => ("windows", WINDOWS),
        CheckList => ("check-list", CHECK_LIST),
        Empty => ("empty", EMPTY),
        Glass => ("glass", GLASS),
        Theme => ("theme", THEME),
        Sparkles => ("sparkles", SPARKLES),
        Confetti => ("confetti", CONFETTI),
    }
    inline {
        Camera => ("camera", CAMERA, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M4 7h3l1.6-2.2h6.8L17 7h3a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V8a1 1 0 0 1 1-1Z"/><circle cx="12" cy="13" r="3.6"/></svg>"#),
        Aperture => ("aperture", APERTURE, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9.4"/><path d="m14.31 8 5.74 9.94"/><path d="M9.69 8h11.48"/><path d="m7.38 12 5.74-9.94"/><path d="M9.69 16 3.95 6.06"/><path d="M14.31 16H2.83"/><path d="m16.62 12-5.74 9.94"/></svg>"#),
        Mirror => ("mirror", MIRROR, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3v18"/><path d="M9 7 4.5 12 9 17V7Z"/><path d="m15 7 4.5 5L15 17V7Z"/></svg>"#),
        SwitchCamera => ("switch-camera", SWITCH_CAMERA, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 0 1 15-6.7L21 8"/><path d="M21 3v5h-5"/><path d="M21 12a9 9 0 0 1-15 6.7L3 16"/><path d="M3 21v-5h5"/></svg>"#),
        Check => ("check", CHECK, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12.5 4.5 4.5L19 7.5"/></svg>"#),
        Folder => ("folder", FOLDER, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7a2 2 0 0 1 2-2h4l2 2.2h8a2 2 0 0 1 2 2V18a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7Z"/></svg>"#),
        Puzzle => ("puzzle", PUZZLE, r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4a2 2 0 0 1 4 0v1h3a1 1 0 0 1 1 1v3h1a2 2 0 0 1 0 4h-1v3a1 1 0 0 1-1 1h-3v-1a2 2 0 0 0-4 0v1H6a1 1 0 0 1-1-1v-3H4a2 2 0 0 1 0-4h1V6a1 1 0 0 1 1-1h3V4Z"/></svg>"#),
    }
}
