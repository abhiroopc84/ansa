//! Native show/hide for the launcher's own top-level window.

use std::ffi::c_void;

const SW_HIDE: i32 = 0;
const SW_SHOW: i32 = 5;

#[link(name = "user32")]
extern "system" {
    fn IsWindow(hwnd: *mut c_void) -> i32;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn ShowWindow(hwnd: *mut c_void, command: i32) -> i32;
    fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
    fn GetForegroundWindow() -> *mut c_void;
    fn GetWindowThreadProcessId(hwnd: *mut c_void, process_id: *mut u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

pub fn set_launcher_visible(hwnd: isize, visible: bool) -> Result<(), String> {
    if hwnd == 0 {
        return Err("cannot change launcher visibility: null window handle".to_owned());
    }
    let window = hwnd as *mut c_void;

    // SAFETY: an arbitrary integer handle is only inspected with IsWindow,
    // which is the supported way to validate an HWND.
    if unsafe { IsWindow(window) } == 0 {
        return Err(
            "cannot change launcher visibility: window handle is not a live window".to_owned(),
        );
    }

    // SAFETY: IsWindow succeeded, so querying the owning thread is safe. The
    // process-id out-parameter is optional and intentionally null.
    let owner_thread = unsafe { GetWindowThreadProcessId(window, std::ptr::null_mut()) };
    // SAFETY: returns the calling thread's id.
    let current_thread = unsafe { GetCurrentThreadId() };
    if owner_thread != current_thread {
        return Err(format!(
            "set_launcher_visible must run on the window's owning UI thread \
             (owner thread {owner_thread}, current thread {current_thread})"
        ));
    }

    if !visible {
        // SAFETY: the handle is live and owned by this thread.
        let previous = unsafe { ShowWindow(window, SW_HIDE) };
        // SAFETY: the same live, thread-owned handle.
        if unsafe { IsWindowVisible(window) } != 0 {
            return Err(format!(
                "launcher window remained visible after ShowWindow(SW_HIDE) (previous state {previous})"
            ));
        }
        return Ok(());
    }

    // SAFETY: the handle is live and owned by this thread.
    unsafe {
        ShowWindow(window, SW_SHOW);
    }
    // SAFETY: same live handle; SetForegroundWindow is subject to Windows
    // foreground-lock policy and may be denied.
    let activation_requested = unsafe { SetForegroundWindow(window) } != 0;
    // SAFETY: returns the current foreground window, or null.
    let foreground = unsafe { GetForegroundWindow() };

    if !activation_requested || foreground != window {
        return Err(
            "launcher window is visible, but Windows denied foreground activation; \
             focus was not restored"
                .to_owned(),
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_handles_are_rejected() {
        assert!(set_launcher_visible(0, true).is_err());
        assert!(set_launcher_visible(1, false).is_err());
    }
}
