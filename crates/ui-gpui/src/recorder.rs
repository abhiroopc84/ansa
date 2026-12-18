//! Shortcut recorder camera.
//!
//! While the recorder is open the launcher must see every key and no other
//! application may act on it — including the Windows key, which the shell would
//! otherwise turn into the Start menu. On Windows that is the low-level capture
//! in `ansa_platform_windows::KeyGrab`; elsewhere the recorder keeps using the
//! window's own key events and this module is inert.

#[cfg(windows)]
use std::sync::Mutex;

#[cfg(windows)]
use ansa_platform_windows::KeyGrab;

/// A key transition captured while recording.
///
/// Off Windows the recorder has no camera, so nothing constructs these; the
/// callers still match on them because the polling path is shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) enum Recorded {
    /// Escape ends the recording and keeps the current shortcut.
    Escape,
    /// An unmodified Enter confirms and closes a shortcut editor.
    Confirm,
    /// A complete chord in the shared grammar, for example `Win+Space`.
    Chord,
    /// The modifier keys currently held (bit 1 Ctrl, 2 Alt, 4 Shift, 8 Win).
    /// The recorder shows them as a live, incomplete keycap preview.
    Modifiers(u8),
    /// A press the grammar cannot accept (unmodified key, arrow, Tab).
    Unusable,
}

#[cfg(windows)]
static CAMERA: Mutex<Option<KeyGrab>> = Mutex::new(None);

/// Installs the camera. Returns an error string when another camera is already
/// installed or the platform refused.
pub(crate) fn start() -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut camera = CAMERA
            .lock()
            .map_err(|_| "recorder state is poisoned".to_owned())?;
        if camera.is_some() {
            return Ok(());
        }
        *camera = Some(KeyGrab::install()?);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

/// Removes the camera. Safe to call when nothing is installed.
pub(crate) fn stop() {
    #[cfg(windows)]
    {
        if let Ok(mut camera) = CAMERA.lock() {
            // Dropping the grab uninstalls the hook and clears queued keys.
            *camera = None;
        }
    }
}

/// True while the camera owns the keyboard.
pub(crate) fn capturing() -> bool {
    #[cfg(windows)]
    {
        CAMERA.lock().is_ok_and(|camera| camera.is_some())
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Takes the keys captured since the last call.
///
/// Only the key-down transitions matter: every one is either Escape, a chord,
/// or a press to explain.
pub(crate) fn take() -> Vec<(Recorded, Option<String>)> {
    #[cfg(windows)]
    {
        let Ok(camera) = CAMERA.lock() else {
            return Vec::new();
        };
        let Some(camera) = camera.as_ref() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for event in camera.drain() {
            // Modifier transitions drive the live keycap preview while the
            // combination is still incomplete (and clear it on release).
            if event.is_modifier() {
                events.push((Recorded::Modifiers(event.modifiers), None));
                continue;
            }
            if !event.down {
                continue;
            }
            if event.is_escape() {
                events.push((Recorded::Escape, None));
            } else if event.key == 0x0D && event.modifiers == 0 {
                events.push((Recorded::Confirm, None));
            } else {
                match event.chord() {
                    Some(chord) => events.push((Recorded::Chord, Some(chord))),
                    None => events.push((Recorded::Unusable, None)),
                }
            }
        }
        events
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}
