//! Linux native insertion host. X11 uses checked XTest injection; Wayland
//! without an input protocol reports CopyFallback honestly.

use ansa_clipboard::{
    ClipboardContent, ClipboardOwner, FocusOutcome, HostFailure, InsertionEvidence, InsertionHost,
    InsertionTarget, ObservedTarget, PasteAttempt, TargetPermission,
};
use std::time::{Duration, Instant};

const X11_TIMEOUT: Duration = Duration::from_millis(500);

#[derive(Debug, Default)]
pub struct LinuxInsertionHost {
    last_write_sequence: Option<u64>,
    counter: u64,
}

impl LinuxInsertionHost {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Resolve the executable name for a process id so terminal destinations can
/// be detected on Linux (X11 and Wayland).
pub fn application_identifier(pid: u32) -> Option<String> {
    if let Ok(exe) = std::fs::read_link(format!("/proc/{pid}/exe")) {
        if let Some(name) = exe.file_name().and_then(|name| name.to_str()) {
            return Some(name.to_owned());
        }
    }
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let first = cmdline.split(|byte| *byte == 0).next()?;
    let text = String::from_utf8_lossy(first);
    std::path::Path::new(text.as_ref())
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

fn wayland_session() -> bool {
    std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v.eq_ignore_ascii_case("wayland"))
        || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
}

#[cfg(target_os = "linux")]
mod x11 {
    use super::*;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, InputFocus, KEY_PRESS_EVENT,
        KEY_RELEASE_EVENT,
    };
    use x11rb::protocol::xtest::ConnectionExt as XtestExt;

    fn connect() -> Option<x11rb::rust_connection::RustConnection> {
        let _ = X11_TIMEOUT;
        x11rb::rust_connection::RustConnection::connect(None)
            .ok()
            .map(|(connection, _screen)| connection)
    }

    fn intern(conn: &impl Connection, name: &str) -> Option<u32> {
        Some(
            conn.intern_atom(false, name.as_bytes())
                .ok()?
                .reply()
                .ok()?
                .atom,
        )
    }

    pub fn active_window() -> Option<(u32, u32)> {
        if wayland_session() {
            return None;
        }
        let conn = connect()?;
        let root = conn.setup().roots.first()?.root;
        let active_atom = intern(&conn, "_NET_ACTIVE_WINDOW")?;
        let pid_atom = intern(&conn, "_NET_WM_PID")?;
        let reply = conn
            .get_property(false, root, active_atom, AtomEnum::WINDOW, 0, 1)
            .ok()?
            .reply()
            .ok()?;
        let window = reply.value32()?.next()?;
        if window == 0 {
            return None;
        }
        let pid = conn
            .get_property(false, window, pid_atom, AtomEnum::CARDINAL, 0, 1)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().and_then(|mut v| v.next()))
            .unwrap_or(0);
        Some((window, pid))
    }

    pub fn window_exists(id: u32) -> bool {
        if wayland_session() || id == 0 {
            return false;
        }
        let Some(conn) = connect() else {
            return false;
        };
        conn.get_window_attributes(id)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some()
    }

    pub fn is_active(id: u32) -> bool {
        active_window().is_some_and(|(w, _)| w == id)
    }

    pub fn activate(id: u32) -> bool {
        if wayland_session() || id == 0 {
            return false;
        }
        let Some(conn) = connect() else {
            return false;
        };
        let Some(root) = conn.setup().roots.first().map(|s| s.root) else {
            return false;
        };
        let Some(active_atom) = intern(&conn, "_NET_ACTIVE_WINDOW") else {
            return false;
        };
        let event = ClientMessageEvent::new(32, id, active_atom, [1, 0, 0, 0, 0]);
        let _ = conn.send_event(
            false,
            root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        );
        let _ = conn.flush();
        let deadline = Instant::now() + X11_TIMEOUT;
        while Instant::now() < deadline {
            if is_active(id) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        let _ = conn.set_input_focus(InputFocus::PARENT, id, x11rb::CURRENT_TIME);
        let _ = conn.flush();
        is_active(id)
    }

    pub fn send_ctrl_v() -> bool {
        if wayland_session() {
            return false;
        }
        let Some(conn) = connect() else {
            return false;
        };
        if conn
            .xtest_get_version(2, 2)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_none()
        {
            return false;
        }
        let setup = conn.setup();
        let first = setup.min_keycode;
        let Some(count) = setup
            .max_keycode
            .checked_sub(first)
            .and_then(|v| v.checked_add(1))
        else {
            return false;
        };
        let Some(mapping) = conn
            .get_keyboard_mapping(first, count)
            .ok()
            .and_then(|c| c.reply().ok())
        else {
            return false;
        };
        let stride = usize::from(mapping.keysyms_per_keycode);
        if stride == 0 {
            return false;
        }
        let code = |symbol: u32| {
            mapping
                .keysyms
                .chunks_exact(stride)
                .position(|group| group[0] == symbol)
                .and_then(|index| u8::try_from(index).ok())
                .and_then(|index| first.checked_add(index))
        };
        let (Some(control), Some(v)) = (code(0xffe3), code(u32::from(b'v'))) else {
            return false;
        };
        let send = |kind: u8, key: u8| {
            conn.xtest_fake_input(kind, key, 0, 0, 0, 0, 0)
                .ok()
                .and_then(|c| c.check().ok())
                .is_some()
        };
        send(KEY_PRESS_EVENT, control)
            && send(KEY_PRESS_EVENT, v)
            && send(KEY_RELEASE_EVENT, v)
            && send(KEY_RELEASE_EVENT, control)
    }
}

pub fn capture_target(generation: u64) -> Option<InsertionTarget> {
    #[cfg(target_os = "linux")]
    {
        let (window, pid) = x11::active_window()?;
        if pid == std::process::id() && pid != 0 {
            return None;
        }
        Some(InsertionTarget {
            process_id: pid,
            process_created_at: 0,
            window_handle: isize::try_from(window).ok()?,
            window_thread_id: 0,
            generation,
            permission: if pid == 0 {
                TargetPermission::Unknown
            } else {
                TargetPermission::Allowed
            },
            foreground: true,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = generation;
        None
    }
}

fn target_window(target: &InsertionTarget) -> Option<u32> {
    u32::try_from(target.window_handle).ok()
}

impl InsertionHost for LinuxInsertionHost {
    fn write_clipboard(&mut self, content: &ClipboardContent) -> Result<u64, HostFailure> {
        ansa_clipboard::write_clipboard_content(content)
            .map_err(|_| HostFailure::ClipboardWrite)?;
        self.counter = self.counter.wrapping_add(1).max(1);
        self.last_write_sequence = Some(self.counter);
        Ok(self.counter)
    }

    fn clipboard_sequence(&mut self) -> u64 {
        self.counter
    }

    fn clipboard_owner(&mut self) -> ClipboardOwner {
        match self.last_write_sequence {
            Some(sequence) if sequence == self.counter && sequence != 0 => ClipboardOwner::Ours,
            Some(_) => ClipboardOwner::Other,
            None => ClipboardOwner::Unknown,
        }
    }

    fn observe_target(&mut self, target: &InsertionTarget) -> Result<ObservedTarget, HostFailure> {
        #[cfg(target_os = "linux")]
        {
            let Some(window) = target_window(target) else {
                return Err(HostFailure::TargetQuery);
            };
            let exists = x11::window_exists(window);
            Ok(ObservedTarget {
                exists,
                process_id: target.process_id,
                process_created_at: 0,
                window_handle: target.window_handle,
                window_thread_id: 0,
                generation: target.generation,
                permission: target.permission,
                secure_input: false,
                ime_composing: false,
                foreground: exists && x11::is_active(window),
            })
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = target;
            Err(HostFailure::TargetQuery)
        }
    }

    fn request_focus(&mut self, target: &InsertionTarget) -> FocusOutcome {
        #[cfg(target_os = "linux")]
        {
            let Some(window) = target_window(target) else {
                return FocusOutcome::Denied;
            };
            if x11::activate(window) {
                FocusOutcome::Granted
            } else {
                FocusOutcome::Denied
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = target;
            FocusOutcome::Denied
        }
    }

    fn send_paste(&mut self, target: &InsertionTarget, expected_sequence: u64) -> PasteAttempt {
        if expected_sequence == 0 || expected_sequence != self.counter {
            return PasteAttempt::Failed;
        }
        #[cfg(target_os = "linux")]
        {
            let Some(window) = target_window(target) else {
                return PasteAttempt::Failed;
            };
            if !x11::is_active(window) {
                return PasteAttempt::Failed;
            }
            if x11::send_ctrl_v() {
                PasteAttempt::Sent
            } else {
                PasteAttempt::Failed
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = target;
            PasteAttempt::Unsupported
        }
    }

    fn observe_insertion(
        &mut self,
        _target: &InsertionTarget,
        _expected: &ClipboardContent,
    ) -> InsertionEvidence {
        InsertionEvidence::Unavailable
    }
}
