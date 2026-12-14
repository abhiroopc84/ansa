//! Bare Windows-key tap plumbing for the launcher.
//!
//! A tap cannot go through `RegisterHotKey`, so the detector lives in a
//! low-level hook (see `ansa_platform_windows::win_tap`) that is installed for
//! as long as the preference asks for it, and drained by the launcher's own
//! poll loop. Keeping the handle in one static means enabling and disabling the
//! setting is just installing or dropping it, with no state left behind.

use std::sync::Mutex;

use ansa_platform_windows::WinTap;

static TAP: Mutex<Option<WinTap>> = Mutex::new(None);

/// Installs the detector if it is not already running.
pub(crate) fn start() -> Result<(), String> {
    let mut tap = TAP
        .lock()
        .map_err(|_| "Windows-key state is poisoned".to_owned())?;
    if tap.is_none() {
        *tap = Some(WinTap::install()?);
    }
    Ok(())
}

/// Drops the detector, handing the Windows key back to the shell.
pub(crate) fn stop() {
    if let Ok(mut tap) = TAP.lock() {
        *tap = None;
    }
}

pub(crate) fn active() -> bool {
    TAP.lock().is_ok_and(|tap| tap.is_some())
}

/// Taps since the last call; also renews the detector's lease.
pub(crate) fn take_taps() -> u32 {
    TAP.lock()
        .ok()
        .and_then(|tap| tap.as_ref().map(WinTap::take_taps))
        .unwrap_or(0)
}
