//! Bare Windows-key taps.
//!
//! `RegisterHotKey` cannot hand an application the Windows key — the shell owns
//! it, so a registration for `VK_LWIN`/`VK_RWIN` fails. The key can still be
//! used as a launcher shortcut with a low-level hook, provided the hook is
//! careful about *which* event it swallows:
//!
//! * the press passes through, so `Win + E`, `Win + Shift + S` and every other
//!   shell chord keeps working (the shell acts on the second key, not on the
//!   Windows key itself);
//! * the release is swallowed **only** when nothing else was pressed while the
//!   key was held, which is exactly the tap that would otherwise open Start.
//!
//! Two safeguards keep this from becoming a stuck key: a tap is reported only
//! while the UI holds a lease (refreshed as it drains), and an expired lease
//! passes the release through so Start works even if the launcher is wedged.

use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const VK_ESCAPE: u16 = 0x1B;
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

const WH_KEYBOARD_LL: i32 = 13;
/// `KBDLLHOOKSTRUCT::flags` bit for input that no keyboard produced. Note that
/// `0x10` is `LLKHF_EXTENDED` — the Windows key always carries it.
const LLKHF_INJECTED: u32 = 0x01;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;
const WM_SYSKEYDOWN: u32 = 0x0104;
const WM_SYSKEYUP: u32 = 0x0105;

/// How long a lease survives without the UI draining taps.
const LEASE_TTL: Duration = Duration::from_secs(2);

type HookHandle = *mut c_void;

#[derive(Debug, Default)]
struct State {
    win_down: Option<Instant>,
    /// Another key or modifier arrived while the Windows key was held.
    chorded: bool,
    taps: u32,
    wins_held: u8,
}

static STATE: Mutex<State> = Mutex::new(State {
    win_down: None,
    chorded: false,
    taps: 0,
    wins_held: 0,
});

static LEASE: Mutex<Option<Instant>> = Mutex::new(None);

/// The decision for one key event, split out so it can be tested without hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Decision {
    Pass,
    Swallow,
}

fn is_win(key: u16) -> bool {
    key == VK_LWIN || key == VK_RWIN
}

fn is_modifier(key: u16) -> bool {
    matches!(
        key,
        VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
    )
}

fn decide(state: &mut State, key: u16, down: bool, live: bool, now: Instant) -> Decision {
    if is_win(key) {
        if down {
            state.win_down = Some(now);
            state.chorded = false;
            state.wins_held = state.wins_held.saturating_add(1);
            return Decision::Pass;
        }
        state.wins_held = state.wins_held.saturating_sub(1);
        let clean = state.win_down.take().is_some() && !state.chorded && state.wins_held == 0;
        state.chorded = false;
        if clean && live {
            state.taps = state.taps.saturating_add(1);
            return Decision::Swallow;
        }
        return Decision::Pass;
    }
    // Any other key while the Windows key is held — a letter, or a modifier
    // such as Win+Shift+S — disqualifies the tap.
    if state.win_down.is_some() && (down || is_modifier(key)) {
        state.chorded = true;
    }
    Decision::Pass
}

pub struct WinTap {
    hook: HookHandle,
}

// SAFETY: the handle is only used by Drop, on the thread that installed it.
unsafe impl Send for WinTap {}

impl std::fmt::Debug for WinTap {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WinTap")
            .field("installed", &!self.hook.is_null())
            .finish()
    }
}

impl Drop for WinTap {
    fn drop(&mut self) {
        if !self.hook.is_null() {
            // SAFETY: the handle came from SetWindowsHookExW and is unhooked once.
            unsafe { UnhookWindowsHookEx(self.hook) };
        }
        if let Ok(mut lease) = LEASE.lock() {
            *lease = None;
        }
    }
}

impl WinTap {
    /// Installs the detector on the calling thread, which must pump messages.
    pub fn install() -> Result<Self, String> {
        if let Ok(mut lease) = LEASE.lock() {
            *lease = Some(Instant::now() + LEASE_TTL);
        }
        // SAFETY: the callback is a plain extern "system" function, the hook is
        // module-wide (thread id 0) and Drop unhooks exactly once.
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(win_tap_proc),
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        if hook.is_null() {
            return Err("the keyboard could not be watched for a Windows-key tap".to_owned());
        }
        Ok(Self { hook })
    }

    /// Returns how many taps happened since the last call and renews the lease.
    /// The lease is what keeps a wedged launcher from eating the Windows key:
    /// without a renewal the release is passed straight through to Start.
    pub fn take_taps(&self) -> u32 {
        if let Ok(mut lease) = LEASE.lock() {
            *lease = Some(Instant::now() + LEASE_TTL);
        }
        match STATE.lock() {
            Ok(mut state) => std::mem::take(&mut state.taps),
            Err(_) => 0,
        }
    }
}

unsafe extern "system" fn win_tap_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code < 0 {
        // SAFETY: required pass-through for a hook that must not process the event.
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    let message = wparam as u32;
    let down = matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN);
    let up = matches!(message, WM_KEYUP | WM_SYSKEYUP);
    if !down && !up {
        // SAFETY: pass non-key messages along untouched.
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    // SAFETY: lparam is the hook's KBDLLHOOKSTRUCT for this event.
    let info = unsafe { &*(lparam as *const KeyboardHookData) };
    let key = info.vk_code as u16;
    if key == VK_ESCAPE {
        // SAFETY: Esc is never ours to interpret.
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    // A swallowed release leaves the system believing the key is still held,
    // so Windows injects a corrective press/release pair at the next key. That
    // pair is not the user, and counting it would double the held-key total and
    // turn the following tap into a chord — so injected input never touches the
    // state machine and always passes straight through.
    if info.flags & LLKHF_INJECTED != 0 {
        // SAFETY: pass the synthetic event along untouched.
        return unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) };
    }
    let live = LEASE
        .lock()
        .ok()
        .and_then(|lease| *lease)
        .is_some_and(|deadline| Instant::now() < deadline);
    let decision = match STATE.lock() {
        Ok(mut state) => decide(&mut state, key, down, live, Instant::now()),
        Err(_) => Decision::Pass,
    };
    if decision == Decision::Swallow {
        return 1;
    }
    // SAFETY: pass the event to the next hook in the chain.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clean_press_and_release_is_a_tap() {
        let mut state = State::default();
        let t = Instant::now();
        assert_eq!(decide(&mut state, VK_LWIN, true, true, t), Decision::Pass);
        assert_eq!(
            decide(&mut state, VK_LWIN, false, true, t),
            Decision::Swallow
        );
        assert_eq!(state.taps, 1);
    }

    #[test]
    fn either_windows_key_taps() {
        let mut state = State::default();
        let t = Instant::now();
        assert_eq!(decide(&mut state, VK_RWIN, true, true, t), Decision::Pass);
        assert_eq!(
            decide(&mut state, VK_RWIN, false, true, t),
            Decision::Swallow
        );
        assert_eq!(state.taps, 1);
    }

    #[test]
    fn a_letter_chord_is_never_swallowed() {
        let mut state = State::default();
        let t = Instant::now();
        decide(&mut state, VK_LWIN, true, true, t);
        assert_eq!(decide(&mut state, 0x45, true, true, t), Decision::Pass); // E
        assert_eq!(decide(&mut state, 0x45, false, true, t), Decision::Pass);
        assert_eq!(decide(&mut state, VK_LWIN, false, true, t), Decision::Pass);
        assert_eq!(state.taps, 0);
    }

    #[test]
    fn a_modifier_chord_is_never_swallowed() {
        let mut state = State::default();
        let t = Instant::now();
        decide(&mut state, VK_LWIN, true, true, t);
        decide(&mut state, VK_LSHIFT, true, true, t);
        assert_eq!(decide(&mut state, VK_LWIN, false, true, t), Decision::Pass);
        assert_eq!(state.taps, 0);
    }

    #[test]
    fn a_stale_lease_passes_the_release_to_start() {
        let mut state = State::default();
        let t = Instant::now();
        decide(&mut state, VK_LWIN, true, false, t);
        assert_eq!(decide(&mut state, VK_LWIN, false, false, t), Decision::Pass);
        assert_eq!(state.taps, 0);
    }

    #[test]
    fn holding_one_windows_key_while_tapping_the_other_is_not_a_tap() {
        let mut state = State::default();
        let t = Instant::now();
        decide(&mut state, VK_LWIN, true, true, t);
        decide(&mut state, VK_RWIN, true, true, t);
        assert_eq!(decide(&mut state, VK_RWIN, false, true, t), Decision::Pass);
        assert_eq!(decide(&mut state, VK_LWIN, false, true, t), Decision::Pass);
        assert_eq!(state.taps, 0);
    }

    #[test]
    fn a_release_without_a_press_is_not_a_tap() {
        let mut state = State::default();
        assert_eq!(
            decide(&mut state, VK_LWIN, false, true, Instant::now()),
            Decision::Pass
        );
        assert_eq!(state.taps, 0);
    }
}
