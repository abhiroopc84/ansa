//! Best-effort foreground application identification per platform.
//!
//! Returns a stable identifier and a human-readable name. When the platform or
//! session cannot identify the foreground application (for example a Wayland
//! session without a compositor-specific protocol) callers get `None` and
//! should use a generic destination label instead of guessing.

/// Observed foreground application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundApplication {
    /// Stable process/bundle/desktop identifier.
    pub id: String,
    /// Human-readable application name for UI.
    pub name: String,
    /// Process identifier when available.
    pub process_id: Option<u32>,
    /// Whether this looks like a terminal emulator destination.
    pub is_terminal: bool,
}

impl ForegroundApplication {
    fn new(id: String, name: String, process_id: Option<u32>) -> Option<Self> {
        let id = id.trim().to_owned();
        if id.is_empty() {
            return None;
        }
        let name = if name.trim().is_empty() {
            id.clone()
        } else {
            name.trim().to_owned()
        };
        let is_terminal = ansa_clipboard::is_terminal_destination(Some(&id), Some(&name));
        Some(Self {
            id,
            name,
            process_id,
            is_terminal,
        })
    }
}

/// Identify the current foreground application, if supported.
#[must_use]
pub fn foreground_application() -> Option<ForegroundApplication> {
    platform::foreground_application()
}

/// Display name suitable for the launcher destination footer.
#[must_use]
pub fn destination_label(app: Option<&ForegroundApplication>) -> String {
    match app {
        Some(app) => format!("Pasting into {}", app.name),
        None => "Pasting into the previous application".to_owned(),
    }
}

#[cfg(windows)]
mod platform {
    use super::ForegroundApplication;

    pub(super) fn foreground_application() -> Option<ForegroundApplication> {
        let (id, name, process_id) = ansa_platform_windows::foreground_application()?;
        ForegroundApplication::new(id, name, Some(process_id))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;

    use super::ForegroundApplication;

    pub(super) fn foreground_application() -> Option<ForegroundApplication> {
        autoreleasepool(|_| {
            let workspace = NSWorkspace::sharedWorkspace();
            let app = workspace.frontmostApplication()?;
            let bundle = app
                .bundleIdentifier()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let name = app
                .localizedName()
                .map(|value| value.to_string())
                .unwrap_or_default();
            let id = if bundle.is_empty() {
                name.clone()
            } else {
                bundle
            };
            let pid = app.processIdentifier();
            ForegroundApplication::new(id, name, u32::try_from(pid).ok().filter(|pid| *pid != 0))
        })
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt};

    use super::ForegroundApplication;

    fn wayland_session() -> bool {
        std::env::var("XDG_SESSION_TYPE").is_ok_and(|value| value.eq_ignore_ascii_case("wayland"))
            || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
    }

    pub(super) fn foreground_application() -> Option<ForegroundApplication> {
        if wayland_session() {
            // A Wayland client cannot query global focus without a
            // compositor-specific protocol (for example wlr-foreign-toplevel or
            // ext-foreign-toplevel-list). Report unknown rather than reading
            // XWayland focus as the real destination.
            return None;
        }
        let connection = x11rb::rust_connection::RustConnection::connect(None)
            .ok()
            .map(|(connection, _screen)| connection)?;
        let screen = connection.setup().roots.first()?;
        let root = screen.root;
        let intern = |name: &str| -> Option<u32> {
            Some(
                connection
                    .intern_atom(false, name.as_bytes())
                    .ok()?
                    .reply()
                    .ok()?
                    .atom,
            )
        };
        let active_atom = intern("_NET_ACTIVE_WINDOW")?;
        let name_atom = intern("_NET_WM_NAME")?;
        let utf8_atom = intern("UTF8_STRING")?;
        let pid_atom = intern("_NET_WM_PID")?;
        let active_reply = connection
            .get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        let window = active_reply.value32()?.next()?;
        if window == 0 {
            return None;
        }
        let title = connection
            .get_property(false, window, name_atom, utf8_atom, 0, 1024)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| String::from_utf8_lossy(&reply.value).into_owned())
            .unwrap_or_default();
        let class = connection
            .get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| {
                let parts: Vec<&[u8]> = reply.value.split(|byte| *byte == 0).collect();
                parts
                    .iter()
                    .rev()
                    .find(|part| !part.is_empty())
                    .map(|part| String::from_utf8_lossy(part).into_owned())
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        let pid = connection
            .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().and_then(|mut values| values.next()));
        let id = if class.is_empty() {
            title.clone()
        } else {
            class.clone()
        };
        let name = if class.is_empty() { title } else { class };
        ForegroundApplication::new(id, name, pid)
    }
}

#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod platform {
    use super::ForegroundApplication;

    pub(super) fn foreground_application() -> Option<ForegroundApplication> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_labels_are_honest() {
        assert_eq!(
            destination_label(None),
            "Pasting into the previous application"
        );
        let app = ForegroundApplication::new(
            "WindowsTerminal".into(),
            "Windows Terminal".into(),
            Some(4),
        )
        .unwrap();
        assert!(app.is_terminal);
        assert_eq!(
            destination_label(Some(&app)),
            "Pasting into Windows Terminal"
        );
        assert!(ForegroundApplication::new("  ".into(), "x".into(), None).is_none());
    }
}
