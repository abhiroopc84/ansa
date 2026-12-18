//! Native show/hide for the launcher's own top-level window.
//!
//! GPUI 0.3.0's Windows `Platform::hide()` is still an empty no-op
//! (`gpui_platform_windows` `platform.rs`: `fn hide(&self) {}`), so the UI
//! layer must explicitly hide/show the HWND it owns. This module is that small, checked
//! native path. It does not enumerate or manipulate arbitrary windows, and it
//! does not restore a previous target; use [`crate::dismiss_launcher`] for the
//! focus-checked dismissal path.
//!
//! Thread affinity: the caller must be on the thread that owns the window (the
//! UI/main thread), not the hotkey worker. This is checked before any state
//! change. `ShowWindow`/`SetForegroundWindow` are never called from the hotkey
//! thread.

use std::{cell::Cell, ffi::c_void};
use windows::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Dwm::{
        DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY,
        DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    },
    Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForSystem, GetDpiForWindow, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::GetCursorPos,
    },
};
use windows::UI::ViewManagement::UISettings;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct Margins {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}

const LAUNCHER_SUBCLASS: usize = 0x414e5341;
const GWL_EXSTYLE: i32 = -20;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WM_MOUSEACTIVATE: u32 = 0x0021;
const WM_MOUSEMOVE: u32 = 0x0200;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_RBUTTONDBLCLK: u32 = 0x0206;
const WM_MBUTTONDOWN: u32 = 0x0207;
const WM_MBUTTONUP: u32 = 0x0208;
const WM_MBUTTONDBLCLK: u32 = 0x0209;
const WM_MOUSEWHEEL: u32 = 0x020a;
const WM_XBUTTONDOWN: u32 = 0x020b;
const WM_XBUTTONUP: u32 = 0x020c;
const WM_XBUTTONDBLCLK: u32 = 0x020d;
const WM_MOUSEHWHEEL: u32 = 0x020e;
const MA_NOACTIVATE: isize = 3;
const GA_ROOT: u32 = 2;
const CWP_SKIPINVISIBLE: u32 = 0x0001;
const CWP_SKIPDISABLED: u32 = 0x0002;
const CWP_SKIPTRANSPARENT: u32 = 0x0004;
/// Transparent gutter around the launcher panel reserved for the GPUI-rendered
/// drop shadow. It can be disabled per launcher window for exact window-capture
/// bounds.
pub const LAUNCHER_SHADOW_INSET: f32 = 20.;
/// Logical launcher panel corner radius shared with the GPUI panel and the
/// Windows Composition backdrop.
pub(crate) const LAUNCHER_CORNER_RADIUS: f32 = 24.;
/// Corner radius used while the shadow gutter is disabled. Matches the default
/// 11 logical-pixel radius applied by external window-shot tools so their mask
/// trims the transparent corner region cleanly.
pub const LAUNCHER_CAPTURE_CORNER_RADIUS: f32 = 11.;

thread_local! {
    // SetWindowPos can synchronously deliver WM_DPICHANGED. During a summon,
    // the requested rectangle already uses the destination monitor's DPI.
    static PLACEMENT: Cell<Option<(*mut c_void, Rect)>> = const { Cell::new(None) };
    // HWND currently using zero gutter/inset for exact window-capture bounds.
    static GUTTERLESS_HWND: Cell<isize> = const { Cell::new(0) };
}

#[link(name = "comctl32")]
extern "system" {
    fn SetWindowSubclass(
        hwnd: *mut c_void,
        callback: unsafe extern "system" fn(*mut c_void, u32, usize, isize, usize, usize) -> isize,
        id: usize,
        reference: usize,
    ) -> i32;
    fn RemoveWindowSubclass(
        hwnd: *mut c_void,
        callback: unsafe extern "system" fn(*mut c_void, u32, usize, isize, usize, usize) -> isize,
        id: usize,
    ) -> i32;
    fn DefSubclassProc(hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize) -> isize;
}

unsafe extern "system" fn launcher_frame_proc(
    hwnd: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
    id: usize,
    _reference: usize,
) -> isize {
    if message == WM_MOUSEACTIVATE && pointer_outside_panel(hwnd) {
        // Clicking the shadow gutter must reach the window beneath instead
        // of focusing the launcher.
        return MA_NOACTIVATE;
    }
    if matches!(
        message,
        WM_MOUSEMOVE
            | WM_LBUTTONDOWN
            | WM_LBUTTONUP
            | WM_LBUTTONDBLCLK
            | WM_RBUTTONDOWN
            | WM_RBUTTONUP
            | WM_RBUTTONDBLCLK
            | WM_MBUTTONDOWN
            | WM_MBUTTONUP
            | WM_MBUTTONDBLCLK
            | WM_MOUSEWHEEL
            | WM_XBUTTONDOWN
            | WM_XBUTTONUP
            | WM_XBUTTONDBLCLK
            | WM_MOUSEHWHEEL
    ) && forward_gutter_mouse_message(hwnd, message, wparam, lparam)
    {
        return 0;
    }
    // Old GPUI reserves resize insets even for a non-resizable popup. Accept
    // the entire proposed client rectangle, without modifying cached upstream.
    if message == 0x0083 {
        return 0;
    } // WM_NCCALCSIZE
    if message == 0x02e0 {
        // Let GPUI update its scale, but don't apply Windows' suggested
        // rectangle: it scales the dimensions from SetWindowPos a second time.
        if let Some((_, rect)) = PLACEMENT.get().filter(|(window, _)| *window == hwnd) {
            // SAFETY: the replacement RECT lives through the synchronous handler.
            return unsafe {
                DefSubclassProc(hwnd, message, wparam, &rect as *const Rect as isize)
            };
        }
    }
    if message == 0x0084 {
        // WM_NCHITTEST: keep the shadow gutter inside the window's client hit
        // path so the subclass can forward mouse messages to the window
        // beneath. Windows only forwards HTTRANSPARENT within one thread, so
        // returning HTTRANSPARENT here would not reach another application.
        let x = (lparam & 0xffff) as i16 as i32;
        let y = ((lparam >> 16) & 0xffff) as i16 as i32;
        if panel_contains_screen_point(hwnd, x, y) == Some(false) {
            return 1; // HTCLIENT; forwarded by forward_gutter_mouse_message
        }
    }
    if message == 0x0082 {
        // WM_NCDESTROY
        if GUTTERLESS_HWND.get() == hwnd as isize {
            GUTTERLESS_HWND.set(0);
        }
        crate::glass_backdrop::destroy(hwnd as isize);
        // SAFETY: remove this exact subclass from its owning window/thread.
        if unsafe { RemoveWindowSubclass(hwnd, launcher_frame_proc, id) } == 0 {
            eprintln!("Cannot remove launcher frame subclass during window destruction");
        }
    }
    // SAFETY: all other messages retain the framework's existing behavior.
    unsafe { DefSubclassProc(hwnd, message, wparam, lparam) }
}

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
    fn GetWindowLongW(hwnd: *mut c_void, index: i32) -> i32;
    fn SetWindowLongW(hwnd: *mut c_void, index: i32, value: i32) -> i32;
    fn GetWindowRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        flags: u32,
    ) -> i32;
    fn PostMessageW(hwnd: *mut c_void, message: u32, wparam: usize, lparam: isize) -> i32;
    fn IsIconic(hwnd: *mut c_void) -> i32;
    fn ScreenToClient(hwnd: *mut c_void, point: *mut POINT) -> i32;
    fn ClientToScreen(hwnd: *mut c_void, point: *mut POINT) -> i32;
    fn ChildWindowFromPointEx(hwnd: *mut c_void, point: POINT, flags: u32) -> *mut c_void;
    fn GetAncestor(hwnd: *mut c_void, flags: u32) -> *mut c_void;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcessId() -> u32;
}

#[cfg(test)]
#[link(name = "gdi32")]
extern "system" {
    fn CreateRectRgn(left: i32, top: i32, right: i32, bottom: i32) -> *mut c_void;
    fn DeleteObject(object: *mut c_void) -> i32;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmExtendFrameIntoClientArea(hwnd: *mut c_void, margins: *const Margins) -> i32;
}

fn owned_window(hwnd: isize) -> Result<*mut c_void, String> {
    let window = hwnd as *mut c_void;
    // SAFETY: inspect only until both liveness and thread ownership are known.
    if hwnd == 0 || unsafe { IsWindow(window) } == 0 {
        return Err("cannot style launcher: invalid window handle".into());
    }
    // SAFETY: live HWND; process-id output is optional.
    if unsafe { GetWindowThreadProcessId(window, std::ptr::null_mut()) != GetCurrentThreadId() } {
        return Err("cannot style launcher outside its owning UI thread".into());
    }
    Ok(window)
}

/// Positions the frameless launcher at the expanded frame's top edge on the
/// pointer monitor. The renderer continues to receive ordinary WM_SIZE events.
pub fn place_launcher(
    hwnd: isize,
    width: f32,
    height: f32,
    expanded_height: f32,
) -> Result<(), String> {
    let window = owned_window(hwnd)?;
    let mut point = POINT::default();
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut dpi_x = 96;
    // SAFETY: owned live HWND, valid output pointers, and native monitor coordinates.
    let dpi_y = unsafe {
        let monitor = if GetCursorPos(&mut point).is_ok() {
            MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(HWND(window), MONITOR_DEFAULTTONEAREST)
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return Err("Could not read the launcher monitor work area".into());
        }
        let mut dpi_y = 96u32;
        // The target monitor decides the physical size. GetDpiForWindow must never
        // be the fallback: on a cross-monitor summon it still describes the monitor
        // the window is parked on, which is exactly how one summon ended up sized
        // for the laptop and the next for the monitor.
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() {
            let system = GetDpiForSystem();
            dpi_x = if system == 0 { 96 } else { system };
            dpi_y = dpi_x;
        }
        if dpi_x == 0 {
            dpi_x = 96;
        }
        if dpi_y == 0 {
            dpi_y = 96;
        }
        dpi_y
    };
    let work = info.rcWork;
    let work_width = work.right - work.left;
    let work_height = work.bottom - work.top;
    let width_native = launcher_frame_extent(hwnd, width, dpi_x).min(work_width);
    let height_native = launcher_frame_extent(hwnd, height, dpi_y).min(work_height);
    let expanded = launcher_frame_extent(hwnd, expanded_height, dpi_y).min(work_height);
    let x = work.left + (work_width - width_native) / 2;
    let y = work.top + (work_height - expanded) / 2;
    let rect = Rect {
        left: x,
        top: y,
        right: x + width_native,
        bottom: y + height_native,
    };
    let previous = PLACEMENT.replace(Some((window, rect)));
    // SAFETY: live HWND on its owning thread; the placement override is scoped
    // to the synchronous native messages sent by this call.
    let positioned = unsafe {
        SetWindowPos(
            window,
            std::ptr::null_mut(),
            x,
            y,
            width_native,
            height_native,
            0x14,
        )
    };
    PLACEMENT.set(previous);
    if positioned == 0 {
        return Err("Could not position the launcher on the current monitor".into());
    }
    crate::glass_backdrop::sync(hwnd);
    Ok(())
}

/// Resize only the bottom edge of the launcher. GPUI's generic Windows resize
/// adds its cached non-client insets, which this frameless HWND does not have.
pub fn resize_launcher_height(hwnd: isize, logical_height: f32) -> Result<(), String> {
    let window = owned_window(hwnd)?;
    let mut bounds = Rect::default();
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: all calls use the validated UI-thread HWND and writable outputs.
    unsafe {
        if GetWindowRect(window, &mut bounds) == 0 {
            return Err("Cannot read launcher bounds".into());
        }
        let dpi = GetDpiForWindow(HWND(window));
        let height = launcher_frame_extent(hwnd, logical_height, if dpi == 0 { 96 } else { dpi });
        let monitor = MonitorFromWindow(HWND(window), MONITOR_DEFAULTTONEAREST);
        let height = if GetMonitorInfoW(monitor, &mut info).as_bool() {
            height.min((info.rcWork.bottom - bounds.top).max(1))
        } else {
            height
        };
        if height != bounds.bottom - bounds.top
            && SetWindowPos(
                window,
                std::ptr::null_mut(),
                0,
                0,
                bounds.right - bounds.left,
                height,
                0x16,
            ) == 0
        {
            return Err("Could not resize launcher height".into());
        }
        // GPUI 0.2.2's Windows backend only updates its renderer from WM_SIZE.
        // Our frameless SetWindowPos can leave that message unobserved, which
        // would keep the DirectComposition surface at the old compact height.
        let width = bounds.right - bounds.left;
        let packed = ((height as u16 as isize) << 16) | (width as u16 as isize);
        if PostMessageW(window, 0x0005, 0, packed) == 0 {
            return Err("Could not notify the launcher of its new size".into());
        }
    }
    crate::glass_backdrop::sync(hwnd);
    Ok(())
}

fn logical_to_native(length: f32, dpi: u32) -> i32 {
    (length * dpi as f32 / 96.).round() as i32
}

pub(crate) fn launcher_shadow_inset_native(hwnd: isize, dpi: u32) -> i32 {
    if GUTTERLESS_HWND.get() == hwnd {
        0
    } else {
        logical_to_native(LAUNCHER_SHADOW_INSET, dpi).max(0)
    }
}

pub(crate) fn launcher_corner_radius_native(hwnd: isize, dpi: u32) -> f32 {
    let radius = if GUTTERLESS_HWND.get() == hwnd {
        LAUNCHER_CAPTURE_CORNER_RADIUS
    } else {
        LAUNCHER_CORNER_RADIUS
    };
    radius * dpi as f32 / 96.
}

fn launcher_frame_extent(hwnd: isize, panel_extent: f32, dpi: u32) -> i32 {
    logical_to_native(panel_extent, dpi) + 2 * launcher_shadow_inset_native(hwnd, dpi)
}

fn panel_contains_screen_point(hwnd: *mut c_void, x: i32, y: i32) -> Option<bool> {
    let mut rect = Rect::default();
    // SAFETY: caller operates on the live launcher HWND; screen coords are
    // supplied by WM_NCHITTEST or GetCursorPos.
    let dpi = if unsafe { GetWindowRect(hwnd, &mut rect) } != 0 {
        let dpi = unsafe { GetDpiForWindow(HWND(hwnd)) };
        if dpi == 0 {
            96
        } else {
            dpi
        }
    } else {
        return None;
    };
    let inset = launcher_shadow_inset_native(hwnd as isize, dpi);
    let panel_left = rect.left + inset;
    let panel_top = rect.top + inset;
    let panel_width = (rect.right - rect.left - 2 * inset).max(1);
    let panel_height = (rect.bottom - rect.top - 2 * inset).max(1);
    let local_x = (x - panel_left) as f32 + 0.5;
    let local_y = (y - panel_top) as f32 + 0.5;
    let radius = launcher_corner_radius_native(hwnd as isize, dpi);
    Some(inside_rounded_rect(
        local_x,
        local_y,
        panel_width as f32,
        panel_height as f32,
        radius,
    ))
}

fn pointer_outside_panel(hwnd: *mut c_void) -> bool {
    let mut point = POINT::default();
    // SAFETY: querying the cursor position is valid on the UI thread.
    if unsafe { GetCursorPos(&mut point) }.is_err() {
        return false;
    }
    panel_contains_screen_point(hwnd, point.x, point.y) == Some(false)
}

fn point_from_lparam(lparam: isize) -> POINT {
    POINT {
        x: (lparam & 0xffff) as i16 as i32,
        y: ((lparam >> 16) & 0xffff) as i16 as i32,
    }
}

fn pack_point(point: POINT) -> isize {
    (((point.y as u16 as usize) << 16) | (point.x as u16 as usize)) as isize
}

struct UnderlyingSearch {
    screen: POINT,
    process_id: u32,
    found: *mut c_void,
}

unsafe extern "system" fn find_underlying_window(
    hwnd: HWND,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::core::BOOL {
    let raw_hwnd = hwnd.0;
    // SAFETY: lparam points at the live search state on this stack frame.
    let search = unsafe { &mut *(lparam.0 as *mut UnderlyingSearch) };
    // SAFETY: all queries operate on candidate top-level windows from
    // EnumWindows; the getters tolerate any HWND.
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(raw_hwnd, &mut pid);
        if pid == search.process_id || IsWindowVisible(raw_hwnd) == 0 || IsIconic(raw_hwnd) != 0 {
            return windows::core::BOOL(1);
        }
        let exstyle = GetWindowLongW(raw_hwnd, GWL_EXSTYLE) as u32;
        if exstyle & WS_EX_TRANSPARENT != 0 {
            return windows::core::BOOL(1);
        }
        let mut rect = Rect::default();
        if GetWindowRect(raw_hwnd, &mut rect) == 0 {
            return windows::core::BOOL(1);
        }
        if search.screen.x < rect.left
            || search.screen.x >= rect.right
            || search.screen.y < rect.top
            || search.screen.y >= rect.bottom
        {
            return windows::core::BOOL(1);
        }
        search.found = raw_hwnd;
    }
    windows::core::BOOL(0)
}

/// Finds the deepest window of another process under a screen point.
fn underlying_window_at(screen: POINT) -> Option<(*mut c_void, *mut c_void)> {
    let mut search = UnderlyingSearch {
        screen,
        // SAFETY: pure kernel32 query.
        process_id: unsafe { GetCurrentProcessId() },
        found: std::ptr::null_mut(),
    };
    // SAFETY: EnumWindows only calls the callback synchronously with our
    // state pointer.
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
            Some(find_underlying_window),
            windows::Win32::Foundation::LPARAM(&mut search as *mut _ as isize),
        );
    }
    if search.found.is_null() {
        return None;
    }
    let root = search.found;
    let mut target = root;
    for _ in 0..8 {
        let mut client = screen;
        // SAFETY: valid live HWND chosen above.
        if unsafe { ScreenToClient(target, &mut client) } == 0 {
            break;
        }
        // SAFETY: valid live HWND and client coordinates.
        let child = unsafe {
            ChildWindowFromPointEx(
                target,
                client,
                CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
            )
        };
        if child.is_null() || child == target {
            break;
        }
        target = child;
    }
    Some((root, target))
}

fn forward_gutter_mouse_message(
    hwnd: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> bool {
    let is_wheel = matches!(message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
    let screen = if is_wheel {
        point_from_lparam(lparam)
    } else {
        let mut point = point_from_lparam(lparam);
        // SAFETY: hwnd is the live launcher and point holds client coords.
        if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
            return false;
        }
        point
    };
    if panel_contains_screen_point(hwnd, screen.x, screen.y) != Some(false) {
        return false;
    }
    let Some((root, target)) = underlying_window_at(screen) else {
        // Swallow gutter input when nothing else owns the point; never let it
        // fall through to the panel or dismiss it as a panel interaction.
        return true;
    };
    let is_button_down = matches!(
        message,
        WM_LBUTTONDOWN
            | WM_RBUTTONDOWN
            | WM_MBUTTONDOWN
            | WM_XBUTTONDOWN
            | WM_LBUTTONDBLCLK
            | WM_RBUTTONDBLCLK
            | WM_MBUTTONDBLCLK
            | WM_XBUTTONDBLCLK
    );
    if is_button_down {
        // SAFETY: activating the real target is the same effect a direct click
        // has; the launcher deactivates and dismisses through its normal path.
        unsafe {
            let _ = SetForegroundWindow(GetAncestor(root, GA_ROOT));
        }
    }
    let forwarded_lparam = if is_wheel {
        lparam
    } else {
        let mut client = screen;
        // SAFETY: valid target HWND and screen point.
        if unsafe { ScreenToClient(target, &mut client) } == 0 {
            return true;
        }
        pack_point(client)
    };
    // SAFETY: queue the message to the live target window; return value is a
    // delivery acknowledgement, not a safety precondition.
    unsafe {
        let _ = PostMessageW(target, message, wparam, forwarded_lparam);
    }
    true
}

fn inside_rounded_rect(x: f32, y: f32, width: f32, height: f32, radius: f32) -> bool {
    if x < 0. || y < 0. || x >= width || y >= height {
        return false;
    }
    let radius = radius.min(width / 2.).min(height / 2.).max(0.);
    let corner_x = if x < radius {
        radius - x
    } else if x > width - radius {
        x - (width - radius)
    } else {
        0.
    };
    let corner_y = if y < radius {
        radius - y
    } else if y > height - radius {
        y - (height - radius)
    } else {
        0.
    };
    corner_x * corner_x + corner_y * corner_y <= radius * radius
}

/// Whether the Windows compositor can supply GPUI's blurred window backdrop.
///
/// Returns a user-facing reason when transparency effects are disabled or the
/// setting cannot be read; `None` means glass is available.
pub fn glass_support() -> Option<&'static str> {
    match UISettings::new().and_then(|settings| settings.AdvancedEffectsEnabled()) {
        Ok(true) => None,
        Ok(false) => Some("Windows transparency effects are turned off"),
        Err(_) => Some("Cannot read Windows transparency settings"),
    }
}

const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_APPWINDOW: u32 = 0x0004_0000;
const SW_SHOWNOACTIVATE: i32 = 4;

/// Enables or disables the transparent shadow gutter and rounded-panel inset
/// for one launcher window. Disabling it makes the native window bounds match
/// the visible panel exactly for window-capture tools.
pub fn set_launcher_shadow_enabled(hwnd: isize, enabled: bool) -> Result<(), String> {
    let _ = owned_window(hwnd)?;
    if enabled {
        if GUTTERLESS_HWND.get() == hwnd {
            GUTTERLESS_HWND.set(0);
        }
    } else {
        GUTTERLESS_HWND.set(hwnd);
    }
    crate::glass_backdrop::sync(hwnd);
    Ok(())
}

/// Shows or hides the launcher as an ordinary taskbar/Alt-Tab application
/// window while keeping its frameless custom composition.
///
/// Windows uses `WS_EX_TOOLWINDOW` for popup surfaces that must stay off the
/// taskbar. Swapping it for `WS_EX_APPWINDOW` gives the demo window a normal
/// taskbar button, icon, title and Alt-Tab entry without changing the GPUI
/// surface geometry.
pub fn set_launcher_taskbar_mode(hwnd: isize, enabled: bool) -> Result<(), String> {
    let window = owned_window(hwnd)?;
    // SAFETY: owned live HWND on its owning thread; GWL_EXSTYLE is a 32-bit value.
    let current = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
    let updated = if enabled {
        (current & !WS_EX_TOOLWINDOW) | WS_EX_APPWINDOW
    } else {
        (current & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW
    };
    if updated == current {
        return Ok(());
    }
    // SAFETY: same live, thread-owned HWND. The taskbar reads these styles when
    // a window is shown, so refresh a currently visible window without stealing
    // focus from the Settings window that owns the toggle.
    let visible = unsafe { IsWindowVisible(window) } != 0;
    unsafe {
        if visible {
            ShowWindow(window, SW_HIDE);
        }
        SetWindowLongW(window, GWL_EXSTYLE, updated as i32);
        if visible {
            ShowWindow(window, SW_SHOWNOACTIVATE);
        }
    }
    crate::glass_backdrop::sync(hwnd);
    Ok(())
}

/// Remove native chrome from a live window owned by the calling UI thread.
/// Windows supplies a default caption when a framework creates a zero-style
/// popup. Set WS_POPUP explicitly and refresh the non-client frame in place.
pub fn make_launcher_frameless(hwnd: isize) -> Result<(), String> {
    let window = owned_window(hwnd)?;
    const CHROME: u32 = 0x00cf0000;
    // SAFETY: live window on its owning thread; GWL_STYLE is a 32-bit value.
    unsafe {
        if SetWindowSubclass(window, launcher_frame_proc, LAUNCHER_SUBCLASS, 0) == 0 {
            return Err("Windows could not install the launcher's client-frame adapter".into());
        }

        let style = GetWindowLongW(window, -16) as u32;
        SetWindowLongW(window, -16, ((style & !CHROME) | 0x80000000) as i32);
        if GetWindowLongW(window, -16) as u32 & CHROME != 0 {
            return Err("Windows did not remove the launcher frame".into());
        }
        // FRAMECHANGED | NOMOVE | NOSIZE | NOZORDER | NOACTIVATE
        if SetWindowPos(window, std::ptr::null_mut(), 0, 0, 0, 0, 0x37) == 0 {
            return Err("Windows could not refresh the launcher frame".into());
        }
        // A nonzero DWM glass margin can draw a square frame behind the rounded panel.
        let _ = DwmExtendFrameIntoClientArea(
            window,
            &Margins {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
            },
        );
        // The GPUI panel is the single authoritative 16 px silhouette. DWM's
        // native rounded-corner clip has a different (smaller) fixed radius
        // and casts a rectangular/system-rounded shadow into the transparent
        // corner cutouts, which reads as a second outline outside the panel.
        // Disable native rounding and non-client rendering so no competing
        // native border or shadow can paint around the panel. Older Windows
        // versions simply ignore these attributes.
        let _ = DwmSetWindowAttribute(
            HWND(window),
            DWMWA_NCRENDERING_POLICY,
            (&DWMNCRP_DISABLED as *const windows::Win32::Graphics::Dwm::DWMNCRENDERINGPOLICY)
                .cast(),
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            HWND(window),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&DWMWCP_DONOTROUND.0 as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
        const DWMWA_COLOR_NONE: u32 = 0xffff_fffe;
        let _ = DwmSetWindowAttribute(
            HWND(window),
            DWMWA_BORDER_COLOR,
            (&DWMWA_COLOR_NONE as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
    if let Err(error) = crate::glass_backdrop::prepare(hwnd) {
        eprintln!("Launcher glass backdrop unavailable: {error}");
    }
    Ok(())
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> u32;
}

/// Shows or hides the launcher's own window.
///
/// `hwnd` is the raw window handle obtained through `raw-window-handle` and
/// must be called on that window's owning UI thread.
///
/// * Hiding uses `ShowWindow(SW_HIDE)`. This helper never restores a previous
///   target; [`crate::dismiss_launcher`] performs the checked foreground
///   capture, hide and restore sequence.
/// * Showing uses `ShowWindow(SW_SHOW)` followed by `SetForegroundWindow` and
///   verifies the resulting foreground window. If Windows denies activation,
///   this returns an error that explicitly says the window is visible but
///   focus was not granted. An `Err` from the show path therefore does not mean
///   the window remained hidden.
///
/// A stale or foreign HWND is rejected before any visibility change, as is a
/// call from a thread other than the window owner.
pub fn set_launcher_topmost(hwnd: isize, topmost: bool) -> Result<(), String> {
    let window = owned_window(hwnd)?;
    let insert_after = if topmost {
        -1isize as *mut c_void
    } else {
        -2isize as *mut c_void
    };
    // NOMOVE | NOSIZE | NOACTIVATE. Changing z-order must never steal focus.
    if unsafe { SetWindowPos(window, insert_after, 0, 0, 0, 0, 0x13) } == 0 {
        return Err("Windows could not update the launcher z-order".into());
    }
    crate::glass_backdrop::sync(hwnd);
    Ok(())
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
        // SAFETY: the handle is live and owned by this thread. ShowWindow's
        // return value is the previous visibility state, not an error code.
        let previous = unsafe { ShowWindow(window, SW_HIDE) };
        // SAFETY: the same live, thread-owned handle.
        if unsafe { IsWindowVisible(window) } != 0 {
            return Err(format!(
                "launcher window remained visible after ShowWindow(SW_HIDE) (previous state {previous})"
            ));
        }
        crate::glass_backdrop::sync(hwnd);
        return Ok(());
    }

    // SAFETY: the handle is live and owned by this thread.
    unsafe {
        ShowWindow(window, SW_SHOW);
    }
    crate::glass_backdrop::sync(hwnd);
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

    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex_style: u32,
            class: *const u16,
            title: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: *mut c_void,
            menu: *mut c_void,
            instance: *mut c_void,
            parameter: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(hwnd: *mut c_void) -> i32;
        fn GetClientRect(hwnd: *mut c_void, bounds: *mut Rect) -> i32;
        fn GetWindowRgn(hwnd: *mut c_void, region: *mut c_void) -> i32;
    }

    struct TestWindow(*mut c_void);
    impl TestWindow {
        fn new() -> Self {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            // SAFETY: built-in class, valid string, no parent and no visibility
            // style; this fixture never appears on the person's desktop.
            let window = unsafe {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    0x80000000,
                    0,
                    0,
                    200,
                    120,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            assert!(!window.is_null());
            Self(window)
        }
    }
    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: this test owns the live hidden window on this thread.
            if unsafe { DestroyWindow(self.0) } == 0 {
                eprintln!("Cannot destroy appearance test window");
            }
        }
    }

    #[test]
    fn shadow_toggle_controls_gutter_inset() {
        let window = TestWindow::new();
        let hwnd = window.0 as isize;
        assert_eq!(launcher_shadow_inset_native(hwnd, 96), 20);
        assert_eq!(launcher_corner_radius_native(hwnd, 96), 24.);
        assert!(set_launcher_shadow_enabled(hwnd, false).is_ok());
        assert_eq!(launcher_shadow_inset_native(hwnd, 96), 0);
        assert_eq!(launcher_corner_radius_native(hwnd, 96), 11.);
        assert!(set_launcher_shadow_enabled(hwnd, true).is_ok());
        assert_eq!(launcher_shadow_inset_native(hwnd, 96), 20);
        assert_eq!(launcher_corner_radius_native(hwnd, 96), 24.);
    }

    #[test]
    fn taskbar_mode_swaps_toolwindow_and_appwindow_styles() {
        let window = TestWindow::new();
        assert!(set_launcher_taskbar_mode(window.0 as isize, true).is_ok());
        // SAFETY: inspect the owned hidden fixture window.
        let ex = unsafe { GetWindowLongW(window.0, GWL_EXSTYLE) } as u32;
        assert_ne!(ex & WS_EX_APPWINDOW, 0);
        assert_eq!(ex & WS_EX_TOOLWINDOW, 0);

        assert!(set_launcher_taskbar_mode(window.0 as isize, false).is_ok());
        // SAFETY: inspect the owned hidden fixture window.
        let ex = unsafe { GetWindowLongW(window.0, GWL_EXSTYLE) } as u32;
        assert_eq!(ex & WS_EX_APPWINDOW, 0);
        assert_ne!(ex & WS_EX_TOOLWINDOW, 0);
    }

    #[test]
    fn frameless_launcher_disables_native_rounding_and_keeps_no_region() {
        use windows::Win32::Graphics::Dwm::DwmGetWindowAttribute;

        let window = TestWindow::new();
        assert!(make_launcher_frameless(window.0 as isize).is_ok());
        let mut bounds = Rect::default();
        let mut client = Rect::default();
        // SAFETY: read only the owned fixture and a scratch GDI region.
        unsafe {
            assert_ne!(GetWindowRect(window.0, &mut bounds), 0);
            assert_ne!(GetClientRect(window.0, &mut client), 0);
            assert_eq!(bounds.right - bounds.left, client.right);
            assert_eq!(bounds.bottom - bounds.top, client.bottom);
            // A window region clips per pixel, so a 16 pt arc stair-steps at
            // fractional scaling. The renderer's rounded surface and the backdrop's
            // composition geometry both antialias, so no region may remain.
            let region = CreateRectRgn(0, 0, 0, 0);
            assert!(!region.is_null());
            let kind = GetWindowRgn(window.0, region);
            assert_ne!(DeleteObject(region), 0);
            assert_eq!(kind, 0, "launcher must not carry a GDI window region");
            let mut preference = 0i32;
            if DwmGetWindowAttribute(
                HWND(window.0),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&mut preference as *mut i32).cast(),
                std::mem::size_of_val(&preference) as u32,
            )
            .is_ok()
            {
                assert_eq!(preference, DWMWCP_DONOTROUND.0);
            }
            let mut non_client_rendering = 0i32;
            if DwmGetWindowAttribute(
                HWND(window.0),
                DWMWA_NCRENDERING_POLICY,
                (&mut non_client_rendering as *mut i32).cast(),
                std::mem::size_of_val(&non_client_rendering) as u32,
            )
            .is_ok()
            {
                assert_eq!(
                    non_client_rendering, DWMNCRP_DISABLED.0,
                    "native DWM non-client shadow must be disabled"
                );
            }
        }
    }
}
