//! Foreground text-selection capture for Quick Actions on Windows.
//!
//! Two paths are used, in order:
//! 1. UI Automation TextPattern on the focused element (no clipboard use).
//! 2. Clipboard fallback: save the text clipboard, send Ctrl+C, read the new
//!    selection, then restore the saved clipboard.
//!
//! Password fields (UIA `IsPassword`), Win32 `ES_PASSWORD` edit controls and
//! secure input desktops are excluded before any read or injected input.
//! Execution is serialized: a second concurrent capture returns `Busy`.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern, UIA_TextPatternId,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetGUIThreadInfo, GetWindowLongW, GUITHREADINFO, GWL_STYLE,
};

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

const ES_PASSWORD: i32 = 0x0020;
const VK_C: u16 = 0x43;
const VK_CONTROL: u16 = 0x11;
const CF_UNICODETEXT_FORMAT: u32 = 13;
const MAX_CAPTURE_CHARS: usize = 100_000;
const CLIPBOARD_WAIT: Duration = Duration::from_millis(600);

static CAPTURE_LOCK: Mutex<()> = Mutex::new(());

/// Capture the selected text in the foreground window.
pub fn capture_selection() -> SelectionOutcome {
    let Ok(_guard) = CAPTURE_LOCK.try_lock() else {
        return SelectionOutcome::Busy;
    };
    if crate::insertion::secure_input_active() {
        return SelectionOutcome::SecureField;
    }
    if focused_control_is_password() {
        return SelectionOutcome::SecureField;
    }
    match uia_selection() {
        UiaResult::Captured(text) => {
            return SelectionOutcome::Captured {
                text,
                method: CaptureMethod::Accessibility,
            };
        }
        UiaResult::SecureField => return SelectionOutcome::SecureField,
        UiaResult::Empty | UiaResult::Unavailable => {}
    }
    if focused_control_is_password() {
        return SelectionOutcome::SecureField;
    }
    clipboard_fallback()
}

enum UiaResult {
    Captured(String),
    Empty,
    SecureField,
    Unavailable,
}

fn uia_selection() -> UiaResult {
    let com = ComGuard::new();
    if !com.initialized {
        return UiaResult::Unavailable;
    }
    let automation: IUIAutomation =
        match unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) } {
            Ok(automation) => automation,
            Err(_) => return UiaResult::Unavailable,
        };
    let element: IUIAutomationElement = match unsafe { automation.GetFocusedElement() } {
        Ok(element) => element,
        Err(_) => return UiaResult::Unavailable,
    };
    if unsafe { element.CurrentIsPassword() }
        .map(|value| value.as_bool())
        .unwrap_or(false)
    {
        return UiaResult::SecureField;
    }
    let pattern: IUIAutomationTextPattern =
        match unsafe { element.GetCurrentPatternAs(UIA_TextPatternId) } {
            Ok(pattern) => pattern,
            Err(_) => return UiaResult::Empty,
        };
    let selection = match unsafe { pattern.GetSelection() } {
        Ok(selection) => selection,
        Err(_) => return UiaResult::Empty,
    };
    let length = unsafe { selection.Length() }.unwrap_or(0);
    if length <= 0 {
        return UiaResult::Empty;
    }
    let range = match unsafe { selection.GetElement(0) } {
        Ok(range) => range,
        Err(_) => return UiaResult::Empty,
    };
    let text = unsafe { range.GetText(-1) }
        .map(|value| value.to_string())
        .unwrap_or_default();
    let text = text.trim_matches('\0').to_owned();
    if text.trim().is_empty() {
        UiaResult::Empty
    } else {
        UiaResult::Captured(text.chars().take(MAX_CAPTURE_CHARS).collect())
    }
}

struct ComGuard {
    initialized: bool,
}

impl ComGuard {
    fn new() -> Self {
        let result = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            initialized: result.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe { CoUninitialize() };
        }
    }
}

/// Check the focused Win32 control for the ES_PASSWORD style.
fn focused_control_is_password() -> bool {
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(0, &mut info).is_err() {
            return false;
        }
        let focus = info.hwndFocus;
        if focus.0.is_null() {
            return false;
        }
        let style = GetWindowLongW(focus, GWL_STYLE) as u32;
        if style & ES_PASSWORD as u32 != 0 {
            return true;
        }
        let mut class_name = [0u16; 64];
        let length = GetClassNameW(focus, &mut class_name);
        if length > 0 {
            let name = String::from_utf16_lossy(&class_name[..length as usize]);
            // Common password control class names in browsers/toolkits.
            let lower = name.to_ascii_lowercase();
            if lower.contains("password") || lower.contains("secure") {
                return true;
            }
        }
        false
    }
}

fn clipboard_fallback() -> SelectionOutcome {
    let before_sequence = unsafe { GetClipboardSequenceNumber() };
    let had_text = unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT_FORMAT) }.is_ok();
    let saved = read_clipboard_text();
    if !send_ctrl_c() {
        return SelectionOutcome::Failed("could not send Ctrl+C to the foreground app".to_owned());
    }
    let deadline = Instant::now() + CLIPBOARD_WAIT;
    let mut captured: Option<String> = None;
    while Instant::now() < deadline {
        let sequence = unsafe { GetClipboardSequenceNumber() };
        if sequence != before_sequence && sequence != 0 {
            if let Some(text) = read_clipboard_text() {
                if !text.trim().is_empty() {
                    captured = Some(text);
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    // Restore the previous clipboard text (or clear the copied text).
    if let Some(saved) = saved {
        let _ = write_clipboard_text(&saved);
    } else if had_text || captured.is_some() {
        let _ = clear_clipboard();
    }
    match captured {
        Some(text) => SelectionOutcome::Captured {
            text: text.chars().take(MAX_CAPTURE_CHARS).collect(),
            method: CaptureMethod::ClipboardFallback,
        },
        None => SelectionOutcome::NothingSelected,
    }
}

fn send_ctrl_c() -> bool {
    let key = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up {
                    KEYBD_EVENT_FLAGS(KEYEVENTF_KEYUP.0)
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [
        key(VK_CONTROL, false),
        key(VK_C, false),
        key(VK_C, true),
        key(VK_CONTROL, true),
    ];
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    sent == inputs.len() as u32
}

fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT_FORMAT).ok()?;
            if handle.0.is_null() {
                return None;
            }
            let global = HGLOBAL(handle.0);
            let pointer = GlobalLock(global);
            if pointer.is_null() {
                return None;
            }
            let mut length = 0usize;
            let units = pointer as *const u16;
            const MAX_UNITS: usize = 1_048_576;
            while length < MAX_UNITS {
                let unit = *units.add(length);
                if unit == 0 {
                    break;
                }
                length += 1;
            }
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(units, length));
            let _ = GlobalUnlock(global);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

fn write_clipboard_text(text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|error| error.to_string())?;
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            return Err("could not lock clipboard memory".to_owned());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, pointer as *mut u8, bytes);
        let _ = GlobalUnlock(global);
        OpenClipboard(None).map_err(|error| error.to_string())?;
        let _ = EmptyClipboard();
        let result = SetClipboardData(
            CF_UNICODETEXT_FORMAT,
            Some(windows::Win32::Foundation::HANDLE(global.0)),
        )
        .map(|_| ())
        .map_err(|error| error.to_string());
        let _ = CloseClipboard();
        if result.is_err() {
            let _ = windows::Win32::Foundation::GlobalFree(Some(global));
        }
        result
    }
}

fn clear_clipboard() -> Result<(), String> {
    unsafe {
        OpenClipboard(None).map_err(|error| error.to_string())?;
        let _ = EmptyClipboard();
        let _ = CloseClipboard();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secure_style_constant_matches_win32() {
        assert_eq!(ES_PASSWORD, 0x20);
        assert_eq!(CF_UNICODETEXT_FORMAT, 13);
    }

    #[test]
    fn clipboard_text_round_trip_when_available() {
        // This test touches the real clipboard only when it can open it; in
        // headless CI the clipboard may be unavailable, so skip gracefully.
        let Some(original) = read_clipboard_text() else {
            return;
        };
        let marker = format!("ansa-selection-test-{}", std::process::id());
        if write_clipboard_text(&marker).is_ok() {
            assert_eq!(read_clipboard_text().as_deref(), Some(marker.as_str()));
            let _ = write_clipboard_text(&original);
        }
    }

    #[test]
    fn capture_serializes_concurrent_calls() {
        let guard = CAPTURE_LOCK.try_lock().unwrap();
        // Simulate a concurrent caller: try_lock must fail while held.
        assert!(CAPTURE_LOCK.try_lock().is_err());
        drop(guard);
        assert!(CAPTURE_LOCK.try_lock().is_ok());
    }
}
