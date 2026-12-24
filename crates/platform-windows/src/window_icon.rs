//! Runtime window icon switching for the embedded ANSA icons.
//!
//! Resource ids are fixed by \`apps/desktop/build.rs\`: \`1\` is the dark app
//! icon, \`2\` the light one, \`3\` the dev build icon and \`4\` the alpha icon.
//! They are loaded as shared module icons and sent to the window as its small
//! and big icons so the taskbar / Alt+Tab artwork follows the build and theme.

use std::ffi::c_void;

type Hicon = *mut c_void;

#[link(name = "user32")]
extern "system" {
    fn LoadImageW(
        instance: *mut c_void,
        name: *const u16,
        kind: u32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> Hicon;
    fn SendMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

const IMAGE_ICON: u32 = 1;
const LR_SHARED: u32 = 0x8000;
const WM_SETICON: u32 = 0x0080;
const ICON_SMALL: usize = 0;
const ICON_BIG: usize = 1;
const SM_CXICON: i32 = 11;
const SM_CYICON: i32 = 12;
const SM_CXSMICON: i32 = 49;
const SM_CYSMICON: i32 = 50;

/// Applies the rounded app icon matching \`light\` to a live window.
pub fn set_app_icon(hwnd: isize, light: bool) -> Result<(), String> {
    if hwnd == 0 {
        return Err("window handle is unavailable".to_owned());
    }
    let resource_id: usize = if light { 2 } else { 1 };
    // SAFETY: GetModuleHandleW(nullptr) returns this process image handle.
    let module = unsafe { GetModuleHandleW(std::ptr::null()) };
    if module.is_null() {
        return Err("application module handle is unavailable".to_owned());
    }
    let mut applied = false;
    for (width_metric, height_metric, slot) in [
        (SM_CXICON, SM_CYICON, ICON_BIG),
        (SM_CXSMICON, SM_CYSMICON, ICON_SMALL),
    ] {
        // SAFETY: GetSystemMetrics reads a fixed system metric.
        let width = unsafe { GetSystemMetrics(width_metric) }.max(1);
        // SAFETY: as above.
        let height = unsafe { GetSystemMetrics(height_metric) }.max(1);
        // SAFETY: a shared icon resource id is a valid MAKEINTRESOURCE value
        // from this process module; LR_SHARED keeps ownership with the module.
        let icon = unsafe {
            LoadImageW(
                module,
                resource_id as *const u16,
                IMAGE_ICON,
                width,
                height,
                LR_SHARED,
            )
        };
        if icon.is_null() {
            continue;
        }
        // SAFETY: hwnd is the caller's live top-level window and a shared icon
        // handle remains valid for the module lifetime.
        unsafe {
            SendMessageW(hwnd as *mut c_void, WM_SETICON, slot, icon as isize);
        }
        applied = true;
    }
    if applied {
        Ok(())
    } else {
        Err(format!("icon resource {resource_id} is unavailable"))
    }
}
