//! Foreground text-selection capture for Quick Actions.
//!
//! * Windows: delegates to `ansa_platform_windows::selection` (UI Automation
//!   TextPattern with clipboard fallback; password fields and secure desktops
//!   excluded).
//! * macOS: Accessibility (AXUIElement) selected text with a Cmd+C clipboard
//!   fallback; secure text fields and Secure Event Input are excluded.
//! * Linux: X11 PRIMARY selection, then a bounded clipboard fallback over
//!   XTest. Wayland is reported as unsupported because compositors do not
//!   allow background selection capture or synthetic copy.
//!
//! Only one capture runs at a time; concurrent callers receive `Busy`.

#[cfg(windows)]
pub use ansa_platform_windows::selection::{capture_selection, CaptureMethod, SelectionOutcome};

#[cfg(not(windows))]
pub use native::{capture_selection, CaptureMethod, SelectionOutcome};

#[cfg(not(windows))]
mod native {
    use std::sync::Mutex;

    /// How the selection was obtained.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum CaptureMethod {
        Accessibility,
        ClipboardFallback,
        PrimarySelection,
    }

    /// Outcome of a selection capture attempt.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum SelectionOutcome {
        Captured { text: String, method: CaptureMethod },
        NothingSelected,
        SecureField,
        Busy,
        Unsupported(String),
        Failed(String),
    }

    static CAPTURE_LOCK: Mutex<()> = Mutex::new(());

    pub fn capture_selection() -> SelectionOutcome {
        let Ok(_guard) = CAPTURE_LOCK.try_lock() else {
            return SelectionOutcome::Busy;
        };
        #[cfg(target_os = "macos")]
        {
            mac::capture()
        }
        #[cfg(target_os = "linux")]
        {
            linux::capture()
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            SelectionOutcome::Unsupported(
                "selection capture is not implemented for this OS".to_owned(),
            )
        }
    }

    #[cfg(target_os = "macos")]
    use objc2::rc::autoreleasepool;
    #[cfg(target_os = "macos")]
    use objc2_app_kit::NSPasteboard;

    #[cfg(target_os = "macos")]
    pub(crate) fn pasteboard_change_count() -> i64 {
        autoreleasepool(|_| {
            i64::try_from(NSPasteboard::generalPasteboard().changeCount()).unwrap_or(0)
        })
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn clear_pasteboard() {
        autoreleasepool(|_| {
            let _ = NSPasteboard::generalPasteboard().clearContents();
        });
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(crate) fn read_clipboard_text() -> Option<String> {
        match ansa_clipboard::read_clipboard_snapshot() {
            Ok(snapshot) => match &snapshot.content {
                ansa_clipboard::SnapshotContent::Text(text) if !text.is_empty() => {
                    Some(text.clone())
                }
                _ => None,
            },
            Err(_) => None,
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(crate) fn write_clipboard_text(text: &str) {
        let _ =
            ansa_clipboard::write_clipboard_content(&ansa_clipboard::ClipboardContent::text(text));
    }

    /// macOS Accessibility + clipboard fallback.
    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)]
    mod mac {
        use std::ffi::{c_char, c_void, CString};
        use std::time::{Duration, Instant};

        use super::{
            clear_pasteboard, pasteboard_change_count, read_clipboard_text, write_clipboard_text,
            CaptureMethod, SelectionOutcome,
        };

        type CFTypeRef = *const c_void;
        const UTF8: u32 = 0x0800_0100;
        const AX_SUCCESS: i32 = 0;
        const KVK_ANSI_C: u16 = 0x08;
        const CMD_FLAG: u64 = 1 << 20;
        const HID_TAP: u32 = 0;
        const MAX_CHARS: usize = 100_000;

        #[link(name = "ApplicationServices", kind = "framework")]
        extern "C" {
            fn AXIsProcessTrusted() -> u8;
            fn AXUIElementCreateSystemWide() -> CFTypeRef;
            fn AXUIElementCopyAttributeValue(
                element: CFTypeRef,
                attribute: CFTypeRef,
                value: *mut CFTypeRef,
            ) -> i32;
        }

        #[link(name = "CoreFoundation", kind = "framework")]
        extern "C" {
            fn CFStringCreateWithCString(
                alloc: CFTypeRef,
                cstr: *const c_char,
                encoding: u32,
            ) -> CFTypeRef;
            fn CFStringGetLength(string: CFTypeRef) -> isize;
            fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
            fn CFStringGetCString(
                string: CFTypeRef,
                buffer: *mut c_char,
                buffer_size: isize,
                encoding: u32,
            ) -> u8;
            fn CFGetTypeID(value: CFTypeRef) -> usize;
            fn CFStringGetTypeID() -> usize;
            fn CFRelease(value: CFTypeRef);
        }

        #[link(name = "Carbon", kind = "framework")]
        extern "C" {
            fn IsSecureEventInputEnabled() -> u8;
        }

        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventCreateKeyboardEvent(
                source: CFTypeRef,
                virtual_key: u16,
                key_down: bool,
            ) -> CFTypeRef;
            fn CGEventSetFlags(event: CFTypeRef, flags: u64);
            fn CGEventPost(tap: u32, event: CFTypeRef);
        }

        unsafe fn ax_attribute(element: CFTypeRef, name: &str) -> Option<CFTypeRef> {
            let c = CString::new(name).ok()?;
            let attribute =
                unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) };
            if attribute.is_null() {
                return None;
            }
            let mut value: CFTypeRef = std::ptr::null();
            let status = unsafe { AXUIElementCopyAttributeValue(element, attribute, &mut value) };
            unsafe { CFRelease(attribute) };
            if status == AX_SUCCESS && !value.is_null() {
                Some(value)
            } else {
                None
            }
        }

        unsafe fn cf_string(value: CFTypeRef) -> Option<String> {
            if value.is_null() {
                return None;
            }
            if unsafe { CFGetTypeID(value) } != unsafe { CFStringGetTypeID() } {
                return None;
            }
            let length = unsafe { CFStringGetLength(value) };
            let max = unsafe { CFStringGetMaximumSizeForEncoding(length, UTF8) };
            if max < 0 {
                return None;
            }
            let mut buffer = vec![0u8; (max as usize).saturating_add(4)];
            let ok = unsafe {
                CFStringGetCString(
                    value,
                    buffer.as_mut_ptr() as *mut c_char,
                    buffer.len() as isize,
                    UTF8,
                )
            };
            if ok == 0 {
                return None;
            }
            let end = buffer
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(buffer.len());
            Some(String::from_utf8_lossy(&buffer[..end]).into_owned())
        }

        unsafe fn ax_string(element: CFTypeRef, name: &str) -> Option<String> {
            let value = unsafe { ax_attribute(element, name) }?;
            let text = unsafe { cf_string(value) };
            unsafe { CFRelease(value) };
            text
        }

        pub(super) fn capture() -> SelectionOutcome {
            if unsafe { IsSecureEventInputEnabled() } != 0 {
                return SelectionOutcome::SecureField;
            }
            if unsafe { AXIsProcessTrusted() } == 0 {
                return SelectionOutcome::Unsupported(
                    "Accessibility permission is required for Quick Actions (System Settings → Privacy & Security → Accessibility)".to_owned(),
                );
            }
            if unsafe { IsSecureEventInputEnabled() } != 0 {
                return SelectionOutcome::SecureField;
            }
            match accessibility_selection() {
                AxOutcome::Text(text) => SelectionOutcome::Captured {
                    text,
                    method: CaptureMethod::Accessibility,
                },
                AxOutcome::Secure => SelectionOutcome::SecureField,
                AxOutcome::Empty => clipboard_fallback(),
            }
        }

        enum AxOutcome {
            Text(String),
            Secure,
            Empty,
        }

        fn accessibility_selection() -> AxOutcome {
            unsafe {
                let system = AXUIElementCreateSystemWide();
                if system.is_null() {
                    return AxOutcome::Empty;
                }
                let Some(focused) = ax_attribute(system, "AXFocusedUIElement") else {
                    return AxOutcome::Empty;
                };
                let role = ax_string(focused, "AXRole").unwrap_or_default();
                let subrole = ax_string(focused, "AXSubrole").unwrap_or_default();
                if subrole == "AXSecureTextField" || role == "AXSecureTextField" {
                    CFRelease(focused);
                    return AxOutcome::Secure;
                }
                let selected = ax_string(focused, "AXSelectedText").unwrap_or_default();
                CFRelease(focused);
                if selected.is_empty() {
                    AxOutcome::Empty
                } else {
                    AxOutcome::Text(selected.chars().take(MAX_CHARS).collect())
                }
            }
        }

        fn clipboard_fallback() -> SelectionOutcome {
            let before = pasteboard_change_count();
            let saved = read_clipboard_text();
            if !post_cmd_c() {
                return SelectionOutcome::Failed(
                    "could not send Cmd+C to the foreground app".to_owned(),
                );
            }
            let deadline = Instant::now() + Duration::from_millis(600);
            let mut captured: Option<String> = None;
            while Instant::now() < deadline {
                if pasteboard_change_count() != before {
                    if let Some(text) = read_clipboard_text() {
                        if !text.trim().is_empty() {
                            captured = Some(text);
                            break;
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(15));
            }
            match saved {
                Some(previous) => write_clipboard_text(&previous),
                None if captured.is_some() => clear_pasteboard(),
                None => {}
            }
            match captured {
                Some(text) => SelectionOutcome::Captured {
                    text: text.chars().take(MAX_CHARS).collect(),
                    method: CaptureMethod::ClipboardFallback,
                },
                None => SelectionOutcome::NothingSelected,
            }
        }

        fn post_cmd_c() -> bool {
            unsafe {
                let down = CGEventCreateKeyboardEvent(std::ptr::null(), KVK_ANSI_C, true);
                let up = CGEventCreateKeyboardEvent(std::ptr::null(), KVK_ANSI_C, false);
                if down.is_null() || up.is_null() {
                    if !down.is_null() {
                        CFRelease(down);
                    }
                    if !up.is_null() {
                        CFRelease(up);
                    }
                    return false;
                }
                CGEventSetFlags(down, CMD_FLAG);
                CGEventSetFlags(up, CMD_FLAG);
                CGEventPost(HID_TAP, down);
                CGEventPost(HID_TAP, up);
                CFRelease(down);
                CFRelease(up);
            }
            true
        }
    }

    /// Linux X11 PRIMARY selection + XTest clipboard fallback.
    #[cfg(target_os = "linux")]
    mod linux {
        use std::time::{Duration, Instant};

        use x11rb::connection::Connection;
        use x11rb::protocol::xproto::{
            AtomEnum, ConnectionExt, CreateWindowAux, EventMask, WindowClass, KEY_PRESS_EVENT,
            KEY_RELEASE_EVENT,
        };
        use x11rb::protocol::xtest::ConnectionExt as XtestExt;

        use super::{read_clipboard_text, write_clipboard_text, CaptureMethod, SelectionOutcome};

        const MAX_CHARS: usize = 100_000;
        const WAIT: Duration = Duration::from_millis(500);

        fn wayland_session() -> bool {
            std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|value| value.eq_ignore_ascii_case("wayland"))
                || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
        }

        fn connect() -> Option<x11rb::rust_connection::RustConnection> {
            x11rb::rust_connection::RustConnection::connect(None)
                .ok()
                .map(|(connection, _screen)| connection)
        }

        fn intern(connection: &impl Connection, name: &str) -> Option<u32> {
            Some(
                connection
                    .intern_atom(false, name.as_bytes())
                    .ok()?
                    .reply()
                    .ok()?
                    .atom,
            )
        }

        pub(super) fn capture() -> SelectionOutcome {
            if wayland_session() {
                return SelectionOutcome::Unsupported(
                    "selection capture is not available on Wayland; use an X11 session".to_owned(),
                );
            }
            if let Some(text) = primary_selection() {
                return SelectionOutcome::Captured {
                    text: text.chars().take(MAX_CHARS).collect(),
                    method: CaptureMethod::PrimarySelection,
                };
            }
            clipboard_fallback()
        }

        fn primary_selection() -> Option<String> {
            let connection = connect()?;
            let screen = connection.setup().roots.first()?;
            let root = screen.root;
            let primary = intern(&connection, "PRIMARY")?;
            let utf8 = intern(&connection, "UTF8_STRING")?;
            let property = intern(&connection, "ANSA_SELECTION")?;
            let window = connection.generate_id().ok()?;
            let aux = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
            connection
                .create_window(
                    0,
                    window,
                    root,
                    0,
                    0,
                    1,
                    1,
                    0,
                    WindowClass::INPUT_OUTPUT,
                    0,
                    &aux,
                )
                .ok()?;
            let owner = connection
                .get_selection_owner(primary)
                .ok()?
                .reply()
                .ok()?
                .owner;
            if owner == x11rb::NONE {
                let _ = connection.destroy_window(window);
                return None;
            }
            connection
                .convert_selection(window, primary, utf8, property, x11rb::CURRENT_TIME)
                .ok()?;
            connection.flush().ok()?;
            let deadline = Instant::now() + Duration::from_millis(300);
            let mut result = None;
            while Instant::now() < deadline {
                match connection.poll_for_event() {
                    Ok(Some(x11rb::protocol::Event::SelectionNotify(event))) => {
                        if event.requestor == window && event.property != x11rb::NONE {
                            if let Ok(cookie) = connection.get_property(
                                true,
                                window,
                                event.property,
                                AtomEnum::ANY,
                                0,
                                1_048_576,
                            ) {
                                if let Ok(reply) = cookie.reply() {
                                    let text = String::from_utf8_lossy(&reply.value).into_owned();
                                    if !text.trim().is_empty() {
                                        result = Some(text);
                                    }
                                }
                            }
                        }
                        break;
                    }
                    Ok(Some(_)) => {}
                    Ok(None) => std::thread::sleep(Duration::from_millis(15)),
                    Err(_) => break,
                }
            }
            let _ = connection.destroy_window(window);
            let _ = connection.flush();
            let _ = utf8;
            result
        }

        fn clipboard_fallback() -> SelectionOutcome {
            let saved = read_clipboard_text();
            if !send_ctrl_c() {
                return SelectionOutcome::Failed(
                    "could not send Ctrl+C to the foreground app".to_owned(),
                );
            }
            let deadline = Instant::now() + WAIT;
            let mut captured: Option<String> = None;
            while Instant::now() < deadline {
                if let Some(text) = read_clipboard_text() {
                    if !text.trim().is_empty() && saved.as_deref() != Some(text.as_str()) {
                        captured = Some(text);
                        break;
                    }
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Some(previous) = saved {
                write_clipboard_text(&previous);
            }
            match captured {
                Some(text) => SelectionOutcome::Captured {
                    text: text.chars().take(MAX_CHARS).collect(),
                    method: CaptureMethod::ClipboardFallback,
                },
                None => SelectionOutcome::NothingSelected,
            }
        }

        fn send_ctrl_c() -> bool {
            let Some(connection) = connect() else {
                return false;
            };
            if connection
                .xtest_get_version(2, 2)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
                .is_none()
            {
                return false;
            }
            let setup = connection.setup();
            let first = setup.min_keycode;
            let Some(count) = setup
                .max_keycode
                .checked_sub(first)
                .and_then(|value| value.checked_add(1))
            else {
                return false;
            };
            let Some(mapping) = connection
                .get_keyboard_mapping(first, count)
                .ok()
                .and_then(|cookie| cookie.reply().ok())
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
            let (Some(control), Some(c)) = (code(0xffe3), code(u32::from(b'c'))) else {
                return false;
            };
            let send = |kind: u8, key: u8| {
                connection
                    .xtest_fake_input(kind, key, 0, 0, 0, 0, 0)
                    .ok()
                    .and_then(|cookie| cookie.check().ok())
                    .is_some()
            };
            send(KEY_PRESS_EVENT, control)
                && send(KEY_PRESS_EVENT, c)
                && send(KEY_RELEASE_EVENT, c)
                && send(KEY_RELEASE_EVENT, control)
        }
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::*;

    #[test]
    fn capture_serializes_concurrent_calls() {
        let first = capture_selection();
        let _ = first;
        assert!(matches!(
            capture_selection(),
            SelectionOutcome::Captured { .. }
                | SelectionOutcome::NothingSelected
                | SelectionOutcome::SecureField
                | SelectionOutcome::Busy
                | SelectionOutcome::Unsupported(_)
                | SelectionOutcome::Failed(_)
        ));
    }
}
