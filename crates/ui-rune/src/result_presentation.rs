//! Semantic presentation shared by the launcher, favorites and feature surfaces.

use ansa_domain::{BuiltinCommand, Command, CommandKind, SearchRole};

use crate::icons::Icon;
use ansa_platform_api::window::management::{self, Operation};

const NATIVE_CLIPBOARD_REPLAY: bool = cfg!(any(windows, target_os = "macos", target_os = "linux"));

pub(crate) struct Presentation {
    pub glyph: Icon,
    pub category: &'static str,
    pub primary: Option<&'static str>,
}

pub(crate) fn command(command: &Command) -> Presentation {
    if command.id.as_str() == crate::daily::CAMERA_COMMAND_ID {
        return Presentation {
            glyph: Icon::Aperture,
            category: "Command",
            primary: Some("Open Camera"),
        };
    }
    if command.id.namespace() == ansa_extensions::EXTENSION_NAMESPACE {
        let manager = command.id.local() == "manage";
        return Presentation {
            glyph: if manager { Icon::Layers } else { Icon::Right },
            category: "Extension",
            primary: Some(if manager {
                "Open Extensions"
            } else {
                "Open Extension"
            }),
        };
    }
    if command.id.namespace() == "launcher-run" {
        return Presentation {
            glyph: Icon::Terminal,
            category: "Script",
            primary: Some("View Output"),
        };
    }
    if command.search_role == SearchRole::WindowManagement {
        if let Some(definition) = management::command(command.id.local()) {
            return Presentation {
                glyph: window_glyph(definition.operation),
                category: "Window",
                primary: Some(definition.operation.primary()),
            };
        }
        if command.id.as_str() == ansa_alpha::WINDOW_MANAGE_COMMAND_ID {
            return Presentation {
                glyph: Icon::Windows,
                category: "Command",
                primary: Some("Open Switch Windows"),
            };
        }
        let (glyph, primary) = match command.id.local() {
            "settings" => (Icon::Settings, "Open Settings"),
            "capture-layout" => (Icon::Copy, "Capture Layout"),
            "new-preset" | "new-layout" => (Icon::Plus, "Create"),
            "layouts" | "presets" => (Icon::WindowLayout, "Browse"),
            id if id.starts_with("custom-") || id.starts_with("layout-") => {
                (Icon::WindowLayout, "Apply Layout")
            }
            _ => (Icon::WindowLayout, "Open Window Management"),
        };
        return Presentation {
            glyph,
            category: "Command",
            primary: Some(primary),
        };
    }
    if command.search_role != SearchRole::Default {
        return feature(command.search_role);
    }
    let (glyph, category, primary) = match &command.kind {
        CommandKind::Application { .. } => (Icon::App, "Application", Some("Open Application")),
        CommandKind::Quicklink { .. } => (Icon::Link, "Quicklink", Some("Open Link")),
        CommandKind::Builtin(BuiltinCommand::Settings) => {
            (Icon::Settings, "Command", Some("Open Settings"))
        }
        CommandKind::Builtin(BuiltinCommand::RefreshApplications) => {
            (Icon::Refresh, "Command", Some("Refresh Applications"))
        }
        CommandKind::Builtin(BuiltinCommand::About) => (Icon::Info, "Command", Some("Open About")),
        CommandKind::Builtin(BuiltinCommand::Confetti) => {
            (Icon::Confetti, "Command", Some("Fire Confetti"))
        }
        CommandKind::Feature { .. } => (Icon::Right, command.kind.label(), Some("Run")),
    };
    Presentation {
        glyph,
        category,
        primary,
    }
}

pub(crate) fn feature(role: SearchRole) -> Presentation {
    let (glyph, category, primary) = match role {
        SearchRole::Setup => (Icon::CheckList, "Command", Some("Start Setup")),
        SearchRole::ClipboardHistory => (
            Icon::ClipboardList,
            "Command",
            Some("Open Clipboard History"),
        ),
        SearchRole::ClipboardText => (Icon::Clipboard, "Clipboard", Some("Copy Text")),
        SearchRole::ClipboardImage => (
            Icon::ClipboardImage,
            "Clipboard",
            NATIVE_CLIPBOARD_REPLAY.then_some("Copy Image"),
        ),
        SearchRole::ClipboardFiles => (
            Icon::ClipboardFile,
            "Clipboard",
            NATIVE_CLIPBOARD_REPLAY.then_some("Copy Files"),
        ),
        SearchRole::Snippets => (Icon::Documents, "Command", Some("Open Snippets")),
        SearchRole::Snippet => (Icon::Doc, "Snippet", Some("Insert Snippet")),
        SearchRole::Scripts => (Icon::Terminal, "Command", Some("Open Scripts")),
        SearchRole::Script => (Icon::Code, "Script", Some("Run Script")),
        SearchRole::WindowManagement => (
            Icon::WindowLayout,
            "Command",
            Some("Open Window Management"),
        ),
        SearchRole::OpenWindow => (Icon::Windows, "Window", Some("Focus Window")),
        SearchRole::Default => (Icon::Right, "Feature", Some("Run")),
    };
    Presentation {
        glyph,
        category,
        primary,
    }
}

pub(crate) fn window_glyph(operation: Operation) -> Icon {
    use Operation::*;
    match operation {
        Minimize | MinimizeDisplay => Icon::WindowMinimize,
        Restore | Undo | ToggleMaximize => Icon::WindowRestore,
        Close => Icon::Close,
        ToggleTopmost => Icon::Pin,
        ToggleFullscreen => Icon::WindowLayout,
        DisplayStep(step) if step < 0 => Icon::WindowDisplayPrevious,
        DisplayStep(_) | Display(_) => Icon::WindowDisplay,
        Focus | FocusStep { .. } => Icon::Windows,
        Move(..) | Position { .. } => Icon::WindowMove,
        _ => Icon::WindowLayout,
    }
}

pub(crate) fn copy_action(command: &Command) -> Option<&'static str> {
    match command.search_role {
        SearchRole::ClipboardText => Some("Copy Text"),
        SearchRole::ClipboardImage => NATIVE_CLIPBOARD_REPLAY.then_some("Copy Image"),
        SearchRole::ClipboardFiles => NATIVE_CLIPBOARD_REPLAY.then_some("Copy Files"),
        SearchRole::Snippet => Some("Copy Snippet"),
        _ => Some(match &command.kind {
            CommandKind::Application { .. } => "Copy Path",
            CommandKind::Quicklink { .. } => "Copy Link",
            _ => "Copy Name",
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ansa_domain::CommandId;

    #[test]
    fn only_the_in_app_camera_command_uses_aperture() {
        let camera = Command::new(
            CommandId::parse(crate::daily::CAMERA_COMMAND_ID).unwrap(),
            "Open Camera",
            CommandKind::Feature {
                namespace: "camera".to_owned(),
            },
        );
        let presentation = command(&camera);
        assert_eq!(presentation.glyph, Icon::Aperture);
        assert_eq!(presentation.primary, Some("Open Camera"));

        let unrelated = Command::new(
            CommandId::parse("app:camera").unwrap(),
            "Camera",
            CommandKind::Application {
                path: r"shell:AppsFolder\Microsoft.WindowsCamera_8wekyb3d8bbwe!App".to_owned(),
            },
        );
        assert_eq!(command(&unrelated).glyph, Icon::App);
    }
}
