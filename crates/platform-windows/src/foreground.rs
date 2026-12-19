//! Windows foreground application identification.

use std::ffi::c_void;

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const MAX_PATH_UNITS: usize = 32_768;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(window: *mut c_void, process_id: *mut u32) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, process_id: u32) -> *mut c_void;
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: u32,
        name: *mut u16,
        size: *mut u32,
    ) -> i32;
}

/// Returns `(stable_id, display_name, process_id)` for the foreground process.
#[must_use]
pub fn foreground_application() -> Option<(String, String, u32)> {
    // SAFETY: no arguments; returns a borrowed window handle or null.
    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return None;
    }
    let mut process_id = 0u32;
    // SAFETY: window is a live handle value; process_id points to a local.
    unsafe { GetWindowThreadProcessId(window, &mut process_id) };
    if process_id == 0 {
        return None;
    }
    // SAFETY: OpenProcess takes scalar arguments and returns an owned handle.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    if process.is_null() {
        return None;
    }
    let mut buffer = vec![0u16; MAX_PATH_UNITS];
    let mut size = buffer.len() as u32;
    // SAFETY: buffer is writable for `size` UTF-16 units and process is live.
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
    // SAFETY: process was opened here and is closed exactly once.
    unsafe { CloseHandle(process) };
    if ok == 0 || size == 0 {
        return None;
    }
    let path = String::from_utf16_lossy(&buffer[..size as usize]);
    let filename = path.rsplit(['\\', '/']).next()?.to_owned();
    let stem = std::path::Path::new(&filename)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(&filename)
        .to_owned();
    Some((stem, display_name(&filename), process_id))
}

fn display_name(filename: &str) -> String {
    if filename.eq_ignore_ascii_case("Code.exe") {
        "Visual Studio Code".to_owned()
    } else if filename.eq_ignore_ascii_case("WindowsTerminal.exe") {
        "Windows Terminal".to_owned()
    } else if filename.eq_ignore_ascii_case("chrome.exe") {
        "Chrome".to_owned()
    } else if filename.eq_ignore_ascii_case("msedge.exe") {
        "Edge".to_owned()
    } else {
        filename.strip_suffix(".exe").unwrap_or(filename).to_owned()
    }
}
