//! Custom rounded glass backdrop compositor for the Windows launcher.
//!
//! Windows 11 only rounds native top-level windows with a fixed system radius,
//! and DWM refuses to round any window that has a GDI window region. The
//! launcher's GPUI panel uses a 24 logical-pixel radius, so instead of fighting
//! DWM with SetWindowRgn we host the acrylic blur in its own non-interactive
//! popup window behind the launcher. The backdrop is a Windows.UI.Composition
//! HostBackdropBrush clipped by a rounded-rectangle geometry at the same
//! physical radius as the GPUI panel. Both windows move, show and hide together.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, mem::size_of, sync::Once};

use windows::core::Interface;
use windows::System::DispatcherQueue;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE,
};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT,
};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBackdropBrush, CompositionBorderMode, CompositionGeometricClip,
    CompositionRoundedRectangleGeometry, Compositor, ContainerVisual, SpriteVisual,
};
use windows_numerics::{Vector2, Vector3};

const BACKDROP_CLASS_NAME: &str = "AnsaGlassBackdrop";
const WS_POPUP: u32 = 0x8000_0000;
const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_SHOWWINDOW: u32 = 0x0040;
const SWP_HIDEWINDOW: u32 = 0x0080;
const WM_NCHITTEST: u32 = 0x0084;
const WM_ERASEBKGND: u32 = 0x0014;
const HTTRANSPARENT: isize = -1;
const DWMWA_USE_HOSTBACKDROPBRUSH: i32 = 17;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct WndClassW {
    style: u32,
    lpfn_wnd_proc: Option<unsafe extern "system" fn(*mut c_void, u32, usize, isize) -> isize>,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: *mut c_void,
    h_icon: *mut c_void,
    h_cursor: *mut c_void,
    hbr_background: *mut c_void,
    lpsz_menu_name: *const u16,
    lpsz_class_name: *const u16,
}

#[repr(C)]
struct AccentPolicy {
    accent_state: i32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttributeData {
    attribute: u32,
    data: *mut c_void,
    size: usize,
}

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(class: *const WndClassW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class_name: *const u16,
        window_name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        param: *mut c_void,
    ) -> *mut c_void;
    fn DefWindowProcW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn DestroyWindow(hwnd: *mut c_void) -> i32;
    fn ShowWindow(hwnd: *mut c_void, command: i32) -> i32;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn GetWindowRect(hwnd: *mut c_void, rect: *mut Rect) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        insert_after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn GetDpiForWindow(hwnd: *mut c_void) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(module_name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

unsafe extern "system" fn backdrop_wnd_proc(
    hwnd: *mut c_void,
    message: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match message {
        // Let every click pass through to whatever is beneath the glass.
        WM_NCHITTEST => HTTRANSPARENT,
        // DirectComposition paints the window; GDI must not clear it.
        WM_ERASEBKGND => 1,
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

static REGISTER_CLASS: Once = Once::new();

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn register_backdrop_class() -> Result<(), String> {
    let mut result = Ok(());
    REGISTER_CLASS.call_once(|| unsafe {
        let class_name = wide(BACKDROP_CLASS_NAME);
        let instance = GetModuleHandleW(std::ptr::null());
        let class = WndClassW {
            style: 0x0003, // CS_HREDRAW | CS_VREDRAW
            lpfn_wnd_proc: Some(backdrop_wnd_proc),
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance: instance,
            h_icon: std::ptr::null_mut(),
            h_cursor: std::ptr::null_mut(),
            hbr_background: std::ptr::null_mut(),
            lpsz_menu_name: std::ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        if RegisterClassW(&class) == 0 {
            result = Err("Windows could not register the glass backdrop window class".into());
        }
    });
    result
}

/// The backdrop surface is clipped exclusively by the Composition rounded
/// geometry. Disable DWM's own non-client frame, shadow, and native corner
/// preference so Windows cannot add a second silhouette around it.
fn disable_native_frame(hwnd: isize) {
    let window = windows::Win32::Foundation::HWND(hwnd as *mut c_void);
    unsafe {
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_NCRENDERING_POLICY,
            (&DWMNCRP_DISABLED as *const windows::Win32::Graphics::Dwm::DWMNCRENDERINGPOLICY)
                .cast(),
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&DWMWCP_DONOTROUND.0 as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        const DWMWA_COLOR_NONE: u32 = 0xffff_fffe;
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_BORDER_COLOR,
            (&DWMWA_COLOR_NONE as *const u32).cast(),
            size_of::<u32>() as u32,
        );
    }
}

fn enable_host_backdrop(hwnd: isize) {
    unsafe {
        let enabled: i32 = 1;
        let _ = DwmSetWindowAttribute(
            windows::Win32::Foundation::HWND(hwnd as *mut c_void),
            DWMWINDOWATTRIBUTE(DWMWA_USE_HOSTBACKDROPBRUSH),
            &enabled as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
    }
    // ACCENT_ENABLE_HOSTBACKDROP = 5. This is the practical switch that lets a
    // desktop HostBackdropBrush sample what is behind the window.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let Some(module) = std::ptr::NonNull::new(module) else {
            return;
        };
        let Some(proc_address) = std::ptr::NonNull::new(GetProcAddress(
            module.as_ptr(),
            b"SetWindowCompositionAttribute\0".as_ptr(),
        )) else {
            return;
        };
        let set_window_composition_attribute: unsafe extern "system" fn(
            *mut c_void,
            *mut WindowCompositionAttributeData,
        ) -> i32 = std::mem::transmute(proc_address.as_ptr());
        let accent = AccentPolicy {
            accent_state: 5,
            accent_flags: 0,
            gradient_color: 0,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttributeData {
            attribute: 0x13, // WCA_ACCENT_POLICY
            data: &accent as *const _ as *mut c_void,
            size: size_of::<AccentPolicy>(),
        };
        let _ = set_window_composition_attribute(hwnd as *mut c_void, &mut data);
    }
}

struct GlassBackdrop {
    main_hwnd: isize,
    hwnd: isize,
    _dispatcher_queue: Option<windows::System::DispatcherQueueController>,
    _compositor: Compositor,
    _target: DesktopWindowTarget,
    _brush: CompositionBackdropBrush,
    root: ContainerVisual,
    visual: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    _clip: CompositionGeometricClip,
    enabled: bool,
}

impl GlassBackdrop {
    fn create(main_hwnd: isize) -> Result<Self, String> {
        register_backdrop_class()?;
        let mut rect = Rect::default();
        if unsafe { GetWindowRect(main_hwnd as *mut c_void, &mut rect) } == 0 {
            rect = Rect {
                left: 0,
                top: 0,
                right: 1,
                bottom: 1,
            };
        }
        let dpi = {
            let dpi = unsafe { GetDpiForWindow(main_hwnd as *mut c_void) };
            if dpi == 0 {
                96
            } else {
                dpi
            }
        };
        let inset = crate::visibility::launcher_shadow_inset_native(main_hwnd, dpi);
        let left = rect.left + inset;
        let top = rect.top + inset;
        let width = (rect.right - rect.left - 2 * inset).max(1);
        let height = (rect.bottom - rect.top - 2 * inset).max(1);
        let class_name = wide(BACKDROP_CLASS_NAME);
        let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };
        let ex_style = WS_EX_TOOLWINDOW
            | WS_EX_TOPMOST
            | WS_EX_TRANSPARENT
            | WS_EX_NOACTIVATE
            | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name.as_ptr(),
                class_name.as_ptr(),
                WS_POPUP,
                left,
                top,
                width,
                height,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinstance,
                std::ptr::null_mut(),
            )
        };
        if hwnd.is_null() {
            return Err("Windows could not create the glass backdrop window".into());
        }
        let hwnd_isize = hwnd as isize;
        disable_native_frame(hwnd_isize);

        let dispatcher_queue = if DispatcherQueue::GetForCurrentThread().is_err() {
            let options = DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            };
            Some(
                unsafe { CreateDispatcherQueueController(options) }.map_err(|error| {
                    format!("Windows could not start the glass compositor dispatcher: {error}")
                })?,
            )
        } else {
            None
        };

        let result = (|| -> Result<Self, String> {
            let compositor = Compositor::new()
                .map_err(|error| format!("Windows could not create a glass compositor: {error}"))?;
            let interop: ICompositorDesktopInterop = compositor.cast().map_err(|error| {
                format!("Windows glass compositor has no desktop target support: {error}")
            })?;
            let target = unsafe {
                interop.CreateDesktopWindowTarget(
                    windows::Win32::Foundation::HWND(hwnd_isize as *mut c_void),
                    false,
                )
            }
            .map_err(|error| {
                format!("Windows could not bind the glass composition target: {error}")
            })?;
            // The clipped backdrop sits under a ContainerVisual root so the
            // antialiased border mode is set on both the composition root and
            // the actual HostBackdropBrush visual (the clip is attached to the
            // SpriteVisual, not the root).
            let root = compositor.CreateContainerVisual().map_err(|error| {
                format!("Windows could not create the glass root visual: {error}")
            })?;
            root.SetBorderMode(CompositionBorderMode::Soft)
                .map_err(|error| {
                    format!("Windows could not soften the glass root border: {error}")
                })?;
            let visual = compositor
                .CreateSpriteVisual()
                .map_err(|error| format!("Windows could not create the glass visual: {error}"))?;
            visual
                .SetBorderMode(CompositionBorderMode::Soft)
                .map_err(|error| {
                    format!("Windows could not soften the glass backdrop border: {error}")
                })?;
            let brush = compositor.CreateHostBackdropBrush().map_err(|error| {
                format!("Windows could not create the host backdrop brush: {error}")
            })?;
            visual.SetBrush(&brush).map_err(|error| {
                format!("Windows could not attach the host backdrop brush: {error}")
            })?;
            let shape = compositor
                .CreateRoundedRectangleGeometry()
                .map_err(|error| {
                    format!("Windows could not create the glass corner geometry: {error}")
                })?;
            let clip = compositor
                .CreateGeometricClipWithGeometry(&shape)
                .map_err(|error| format!("Windows could not clip the glass geometry: {error}"))?;
            visual.SetClip(&clip).map_err(|error| {
                format!("Windows could not attach the glass corner clip: {error}")
            })?;
            let child: windows::UI::Composition::Visual = visual
                .cast()
                .map_err(|error| format!("Windows could not parent the glass visual: {error}"))?;
            root.Children()
                .and_then(|children| children.InsertAtBottom(&child))
                .map_err(|error| {
                    format!("Windows could not add the glass visual to its root: {error}")
                })?;
            target
                .SetRoot(&root)
                .map_err(|error| format!("Windows could not mount the glass visual: {error}"))?;
            enable_host_backdrop(hwnd_isize);
            Ok(Self {
                main_hwnd,
                hwnd: hwnd_isize,
                _dispatcher_queue: dispatcher_queue,
                _compositor: compositor,
                _target: target,
                _brush: brush,
                root,
                visual,
                shape,
                _clip: clip,
                enabled: false,
            })
        })();
        if result.is_err() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
        result
    }

    fn sync(&mut self) {
        let mut rect = Rect::default();
        if unsafe { GetWindowRect(self.main_hwnd as *mut c_void, &mut rect) } == 0 {
            return;
        }
        let dpi = unsafe { GetDpiForWindow(self.main_hwnd as *mut c_void) };
        let dpi = if dpi == 0 { 96 } else { dpi };
        let inset = crate::visibility::launcher_shadow_inset_native(self.main_hwnd, dpi);
        let panel_left = rect.left + inset;
        let panel_top = rect.top + inset;
        // The GPUI shadow gutter belongs to the main window only. The acrylic
        // backdrop stays aligned with the actual rounded panel.
        let width = (rect.right - rect.left - 2 * inset).max(1);
        let height = (rect.bottom - rect.top - 2 * inset).max(1);
        let radius = crate::visibility::launcher_corner_radius_native(self.main_hwnd, dpi)
            .round()
            .max(1.);
        let size = Vector2 {
            X: width as f32,
            Y: height as f32,
        };
        let _ = self.root.SetSize(size);
        let _ = self.shape.SetSize(size);
        let _ = self.shape.SetCornerRadius(Vector2 {
            X: radius,
            Y: radius,
        });
        let _ = self.visual.SetSize(size);
        let _ = self.visual.SetOffset(Vector3 {
            X: 0.,
            Y: 0.,
            Z: 0.,
        });
        if std::env::var_os("ANSA_GLASS_DIAGNOSTICS").is_some() {
            let companion_rect = {
                let mut rect = Rect::default();
                if unsafe { GetWindowRect(self.hwnd as *mut c_void, &mut rect) } == 0 {
                    Rect::default()
                } else {
                    rect
                }
            };
            let companion_dpi = unsafe { GetDpiForWindow(self.hwnd as *mut c_void) };
            let shape_size = self.shape.Size().ok();
            let shape_offset = self.shape.Offset().ok();
            let shape_radius = self.shape.CornerRadius().ok();
            let visual_size = self.visual.Size().ok();
            let visual_offset = self.visual.Offset().ok();
            let root_border = self.root.BorderMode().map(|mode| mode.0).unwrap_or(-1);
            let visual_border = self.visual.BorderMode().map(|mode| mode.0).unwrap_or(-1);
            let has_clip = self.visual.Clip().is_ok();
            eprintln!(
                "Ansa glass diagnostics: main_hwnd={:#x} main_rect=({}, {}, {}, {}) main_size={}x{} gutter_inset={} dpi={} scale={:.3} panel_logical={:.2}x{:.2} radius_physical={:.2} | companion_hwnd={:#x} companion_rect=({}, {}, {}, {}) companion_panel_rect=({}, {}, {}, {}) companion_size={}x{} companion_dpi={} | root_border={} visual_border={} clip_attached={} root_size=({:.2},{:.2}) visual_size=({:.2},{:.2}) visual_offset=({:.2},{:.2}) shape_size=({:.2},{:.2}) shape_offset=({:.2},{:.2}) shape_radius=({:.2},{:.2})",
                self.main_hwnd,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                rect.right - rect.left,
                rect.bottom - rect.top,
                inset,
                dpi,
                dpi as f32 / 96.,
                width as f32 * 96. / dpi as f32,
                height as f32 * 96. / dpi as f32,
                radius,
                self.hwnd,
                companion_rect.left,
                companion_rect.top,
                companion_rect.right,
                companion_rect.bottom,
                panel_left,
                panel_top,
                panel_left + width,
                panel_top + height,
                companion_rect.right - companion_rect.left,
                companion_rect.bottom - companion_rect.top,
                companion_dpi,
                root_border,
                visual_border,
                has_clip,
                self.root.Size().map(|s| s.X).unwrap_or(-1.),
                self.root.Size().map(|s| s.Y).unwrap_or(-1.),
                visual_size.map(|s| s.X).unwrap_or(-1.),
                visual_size.map(|s| s.Y).unwrap_or(-1.),
                visual_offset.map(|s| s.X).unwrap_or(-1.),
                visual_offset.map(|s| s.Y).unwrap_or(-1.),
                shape_size.map(|s| s.X).unwrap_or(-1.),
                shape_size.map(|s| s.Y).unwrap_or(-1.),
                shape_offset.map(|s| s.X).unwrap_or(-1.),
                shape_offset.map(|s| s.Y).unwrap_or(-1.),
                shape_radius.map(|s| s.X).unwrap_or(-1.),
                shape_radius.map(|s| s.Y).unwrap_or(-1.),
            );
        }
        let main_visible = unsafe { IsWindowVisible(self.main_hwnd as *mut c_void) } != 0;
        let should_show = self.enabled && main_visible;
        if should_show {
            unsafe {
                ShowWindow(self.hwnd as *mut c_void, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(
                    self.hwnd as *mut c_void,
                    self.main_hwnd as *mut c_void,
                    panel_left,
                    panel_top,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        } else {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd as *mut c_void,
                    self.main_hwnd as *mut c_void,
                    panel_left,
                    panel_top,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_HIDEWINDOW,
                );
                ShowWindow(self.hwnd as *mut c_void, SW_HIDE);
            }
        }
    }
}

thread_local! {
    static BACKDROPS: RefCell<HashMap<isize, GlassBackdrop>> = RefCell::new(HashMap::new());
}

pub fn prepare(main_hwnd: isize) -> Result<(), String> {
    BACKDROPS.with(|backdrops| {
        let mut backdrops = backdrops.borrow_mut();
        if let std::collections::hash_map::Entry::Vacant(entry) = backdrops.entry(main_hwnd) {
            entry.insert(GlassBackdrop::create(main_hwnd)?);
        }
        Ok(())
    })
}

pub fn available(main_hwnd: isize) -> bool {
    BACKDROPS.with(|backdrops| backdrops.borrow().contains_key(&main_hwnd))
}

pub fn set_enabled(main_hwnd: isize, enabled: bool) {
    BACKDROPS.with(|backdrops| {
        if let Some(backdrop) = backdrops.borrow_mut().get_mut(&main_hwnd) {
            backdrop.enabled = enabled;
            backdrop.sync();
        }
    });
}

pub fn sync(main_hwnd: isize) {
    BACKDROPS.with(|backdrops| {
        if let Some(backdrop) = backdrops.borrow_mut().get_mut(&main_hwnd) {
            backdrop.sync();
        }
    });
}

pub fn destroy(main_hwnd: isize) {
    BACKDROPS.with(|backdrops| {
        if let Some(backdrop) = backdrops.borrow_mut().remove(&main_hwnd) {
            unsafe {
                let _ = DestroyWindow(backdrop.hwnd as *mut c_void);
            }
        }
    });
}
