//! Exclusive keyboard capture for the shortcut recorder.
//!
//! A normal window never sees the Windows key as a shortcut: the shell consumes
//! it to open Start, the launcher loses focus, and the chord can never be
//! recorded. The recorder therefore installs a low-level keyboard hook for the
//! duration of the recording. The hook runs before the rest of the system, so
//! returning 1 swallows the key — no other application sees it — and the
//! callback queues the keys for the UI to read back.
//!
//! Contract:
//! * Install and drain on the UI thread. `WH_KEYBOARD_LL` is delivered to the
//!   thread that installed it, so the hook is only serviced while that thread
//!   pumps messages.
//! * The camera is self-limiting: every drain extends a short deadline, and the
//!   hook passes keys through once it expires. A stalled UI can never leave the
//!   keyboard swallowed.
//! * Dropping [`KeyGrab`] removes the hook and clears queued keys.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const WH_KEYBOARD_LL: i32 = 13;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;

const VK_ESCAPE: u16 = 0x1B;
const VK_TAB: u16 = 0x09;
const VK_SPACE: u16 = 0x20;
const VK_SHIFT: u16 = 0x10;
const VK_CONTROL: u16 = 0x11;
const VK_MENU: u16 = 0x12;
const VK_LSHIFT: u16 = 0xA0;
const VK_RSHIFT: u16 = 0xA1;
const VK_LCONTROL: u16 = 0xA2;
const VK_RCONTROL: u16 = 0xA3;
const VK_LMENU: u16 = 0xA4;
const VK_RMENU: u16 = 0xA5;
const VK_LWIN: u16 = 0x5B;
const VK_RWIN: u16 = 0x5C;

/// Modifier bits, matching the shortcut grammar's canonical order.
const CTRL: u8 = 1;
const ALT: u8 = 2;
const SHIFT: u8 = 4;
const SUPER: u8 = 8;

/// How long the camera keeps swallowing without being drained.
const LEASE: Duration = Duration::from_secs(5);

type HookHandle = *mut c_void;

#[repr(C)]
struct KeyboardHookData {
    vk_code: u32,
    scan_code: u32,
    flags: u32,
    time: u32,
    extra_info: usize,
}

extern "system" {
    fn SetWindowsHookExW(
        hook: i32,
        procedure: Option<unsafe extern "system" fn(i32, usize, isize) -> isize>,
        module: *mut c_void,
        thread_id: u32,
    ) -> HookHandle;
    fn UnhookWindowsHookEx(hook: HookHandle) -> i32;
    fn CallNextHookEx(hook: HookHandle, code: i32, wparam: usize, lparam: isize) -> isize;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetLastError() -> u32;
}

/// One key transition seen by the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GrabEvent {
    /// Virtual key code, for example `0x20` for Space.
    pub key: u16,
    /// Modifiers held at the moment of the event.
    pub modifiers: u8,
    /// True for key-down, false for key-up.
    pub down: bool,
}

impl GrabEvent {
    /// True for Escape, which cancels recording.
    pub fn is_escape(self) -> bool {
        self.key == VK_ESCAPE
    }

    /// True when the event itself is a modifier key press.
    pub fn is_modifier(self) -> bool {
        matches!(
            self.key,
            VK_SHIFT
                | VK_CONTROL
                | VK_MENU
                | VK_LSHIFT
                | VK_RSHIFT
                | VK_LCONTROL
                | VK_RCONTROL
                | VK_LMENU
                | VK_RMENU
                | VK_LWIN
                | VK_RWIN
        )
    }

    /// The chord this key press represents, in the shared shortcut grammar.
    ///
    /// Returns `None` for a lone modifier and for keys the launcher cannot
    /// register (arrows, Enter, Tab, punctuation), so the caller can explain
    /// instead of silently ignoring the press.
    pub fn chord(self) -> Option<String> {
        let key = match self.key {
            VK_SPACE => "Space".to_owned(),
            0x30..=0x39 | 0x41..=0x5A => char::from(self.key as u8).to_string(),
            0x70..=0x87 => format!("F{}", self.key - 0x6F),
            _ => return None,
        };
        let mut parts = Vec::with_capacity(4);
        if self.modifiers & CTRL != 0 {
            parts.push("Ctrl");
        }
        if self.modifiers & ALT != 0 {
            parts.push("Alt");
        }
        if self.modifiers & SHIFT != 0 {
            parts.push("Shift");
        }
        if self.modifiers & SUPER != 0 {
            parts.push("Win");
        }
        if parts.is_empty() {
            return None;
        }
        parts.push(&key);
        Some(parts.join("+"))
    }
}

struct Camera {
    pressed: [bool; 256],
    events: Vec<GrabEvent>,
    lease: Option<Instant>,
    tab_navigation: bool,
}

static CAMERA: Mutex<Camera> = Mutex::new(Camera {
    pressed: [false; 256],
    events: Vec::new(),
    lease: None,
    tab_navigation: false,
});

static INSTALLED: AtomicBool = AtomicBool::new(false);

fn lock() -> MutexGuard<'static, Camera> {
    // A poisoned camera only means one panic while draining; the state is a
    // plain queue, so recovering is safe and preferable to losing the hook.
    CAMERA
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code < 0 {
        // SAFETY: the hook was installed by this module; passing the event on
        // is required by the hook contract for codes below zero.
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    let message = wparam as u32;
    let down = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    let up = matches!(message, WM_KEYUP | WM_SYSKEYUP);
    if !down && !up {
        // SAFETY: as above.
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    // SAFETY: lparam is the hook's KBDLLHOOKSTRUCT for this event.
    let info = unsafe { &*(lparam as *const KeyboardHookData) };
    let key = info.vk_code as u16;
    let swallow = match CAMERA.try_lock() {
        // Contention means the UI is mid-drain; letting the key through is the
        // safe failure mode, and the lease still bounds the session.
        Err(_) => false,
        Ok(mut camera) => {
            let live = camera
                .lease
                .is_some_and(|deadline| Instant::now() < deadline);
            if !live {
                camera.lease = None;
                false
            } else if camera.tab_navigation && key == VK_TAB && camera.modifiers() == 0 {
                // Keep regular Tab traversal available to the Settings field.
                false
            } else {
                camera.apply(key, down);
                true
            }
        }
    };
    if swallow {
        1
    } else {
        // SAFETY: as above.
        unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
    }
}

impl Camera {
    fn modifiers(&self) -> u8 {
        let held = |key: u16| self.pressed[usize::from(key)];
        let ctrl = held(VK_CONTROL) || held(VK_LCONTROL) || held(VK_RCONTROL);
        let alt = held(VK_MENU) || held(VK_LMENU) || held(VK_RMENU);
        let shift = held(VK_SHIFT) || held(VK_LSHIFT) || held(VK_RSHIFT);
        let logo = held(VK_LWIN) || held(VK_RWIN);
        (u8::from(ctrl) * CTRL)
            | (u8::from(alt) * ALT)
            | (u8::from(shift) * SHIFT)
            | (u8::from(logo) * SUPER)
    }

    fn apply(&mut self, key: u16, down: bool) {
        if let Some(pressed) = self.pressed.get_mut(usize::from(key)) {
            // An auto-repeated key is still part of the same recording.
            if *pressed == down {
                return;
            }
            *pressed = down;
        }
        self.events.push(GrabEvent {
            key,
            modifiers: self.modifiers(),
            down,
        });
    }
}

/// An installed keyboard camera. Dropping it restores normal input.
#[derive(Debug)]
pub struct KeyGrab {
    /// The `HHOOK` value, kept as an integer so the type stays `Send` for the
    /// UI-side holder. It is only ever used on the thread that installed it.
    hook: usize,
}

impl KeyGrab {
    /// Install the camera. Must be called on the UI thread, which owns the
    /// message loop the hook is delivered to.
    pub fn install() -> Result<Self, String> {
        Self::install_with_tab_navigation(false)
    }

    /// Install capture with the option to pass plain Tab to the focused window.
    pub fn install_with_tab_navigation(tab_navigation: bool) -> Result<Self, String> {
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return Err("the shortcut recorder is already capturing keys".to_owned());
        }
        {
            let mut camera = lock();
            camera.pressed.fill(false);
            camera.events.clear();
            camera.lease = Some(Instant::now() + LEASE);
            camera.tab_navigation = tab_navigation;
        }
        // SAFETY: the hook procedure is a plain function; a null module handle
        // resolves to the current process image, which is what a low-level
        // hook of this kind needs.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_proc),
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        if hook.is_null() {
            INSTALLED.store(false, Ordering::SeqCst);
            // SAFETY: no state is borrowed; the error code is process-wide.
            let code = unsafe { GetLastError() };
            return Err(format!("keyboard capture could not start (error {code})"));
        }
        Ok(Self {
            hook: hook as usize,
        })
    }

    /// Take the keys seen since the last call and extend the lease.
    pub fn drain(&self) -> Vec<GrabEvent> {
        let mut camera = lock();
        camera.lease = Some(Instant::now() + LEASE);
        std::mem::take(&mut camera.events)
    }
}

impl Drop for KeyGrab {
    fn drop(&mut self) {
        // SAFETY: the handle came from SetWindowsHookExW in install() and this
        // is the only place it is released.
        unsafe { UnhookWindowsHookEx(self.hook as HookHandle) };
        INSTALLED.store(false, Ordering::SeqCst);
        let mut camera = lock();
        camera.pressed.fill(false);
        camera.events.clear();
        camera.lease = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chords_use_the_shared_grammar_and_include_win() {
        let win_space = GrabEvent {
            key: VK_SPACE,
            modifiers: SUPER,
            down: true,
        };
        assert_eq!(win_space.chord().as_deref(), Some("Win+Space"));

        let chord = GrabEvent {
            key: 0x4B,
            modifiers: CTRL | ALT,
            down: true,
        };
        assert_eq!(chord.chord().as_deref(), Some("Ctrl+Alt+K"));

        let function = GrabEvent {
            key: 0x70,
            modifiers: CTRL,
            down: true,
        };
        assert_eq!(function.chord().as_deref(), Some("Ctrl+F1"));
    }

    #[test]
    fn lone_modifiers_and_unregisterable_keys_have_no_chord() {
        let lone = GrabEvent {
            key: VK_LWIN,
            modifiers: SUPER,
            down: true,
        };
        assert!(lone.is_modifier());
        assert_eq!(lone.chord(), None);

        let arrow = GrabEvent {
            key: 0x25,
            modifiers: CTRL,
            down: true,
        };
        assert_eq!(arrow.chord(), None);

        let unmodified = GrabEvent {
            key: 0x20,
            modifiers: 0,
            down: true,
        };
        assert_eq!(unmodified.chord(), None);
    }

    #[test]
    fn camera_tracks_modifiers_across_key_transitions() {
        let mut camera = Camera {
            pressed: [false; 256],
            events: Vec::new(),
            lease: Some(Instant::now() + LEASE),
            tab_navigation: false,
        };
        camera.apply(VK_LCONTROL, true);
        camera.apply(VK_RCONTROL, true);
        camera.apply(VK_LCONTROL, false);
        camera.apply(0x4B, true);
        camera.apply(0x4B, true);
        camera.apply(0x4B, false);
        camera.apply(VK_RCONTROL, false);
        camera.apply(0x4B, true);
        let keys: Vec<u8> = camera
            .events
            .iter()
            .filter(|event| event.down && event.key == 0x4B)
            .map(|event| event.modifiers)
            .collect();
        assert_eq!(keys, vec![CTRL, 0]);
    }
}
