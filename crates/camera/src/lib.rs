//! An opt-in camera preview and photo session. Frames stay in memory until a
//! caller explicitly captures a photo to a local path.

#![deny(unsafe_op_in_unsafe_fn)]

use std::path::PathBuf;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
mod windows;

/// A camera available for the current session.
#[derive(Clone, Debug)]
pub struct CameraDevice {
    pub id: String,
    pub name: String,
}

/// Packed, top-down RGBA pixels, in the camera's original orientation.
#[derive(Debug)]
pub struct CameraFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct CameraSnapshot {
    pub devices: Vec<CameraDevice>,
    pub selected: Option<String>,
    pub frame: Option<Arc<CameraFrame>>,
    pub error: Option<String>,
    pub photo: Option<Result<PathBuf, String>>,
    pub loading: bool,
}

/// Holds the camera open until dropped. Opening, switching and saving run
/// off the UI thread.
pub struct CameraSession {
    state: Arc<Mutex<CameraSnapshot>>,
    #[cfg(windows)]
    commands: Option<std::sync::mpsc::Sender<windows::Message>>,
    #[cfg(windows)]
    stopped: Arc<AtomicBool>,
}

impl CameraSession {
    pub fn start() -> Self {
        let state = Arc::new(Mutex::new(CameraSnapshot {
            loading: true,
            ..Default::default()
        }));
        #[cfg(windows)]
        let stopped = Arc::new(AtomicBool::new(false));
        #[cfg(windows)]
        let commands = windows::start(&state, &stopped);
        #[cfg(not(windows))]
        {
            let mut state = state.lock().unwrap();
            state.loading = false;
            state.error = Some("Open Camera is currently available on Windows.".into());
        }
        Self {
            state,
            #[cfg(windows)]
            commands,
            #[cfg(windows)]
            stopped,
        }
    }

    pub fn snapshot(&self) -> CameraSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn select(&self, id: &str) {
        #[cfg(windows)]
        if let Some(commands) = &self.commands {
            let _ = commands.send(windows::Message::Select(id.to_owned()));
        }
        #[cfg(not(windows))]
        let _ = id;
    }

    /// Save the frame selected by the caller, even if the preview advances
    /// while the user is choosing a destination.
    pub fn capture_frame(&self, frame: Arc<CameraFrame>, mirrored: bool, destination: PathBuf) {
        let mut state = self.state.lock().unwrap();
        #[cfg(windows)]
        if self.commands.as_ref().is_some_and(|commands| {
            commands
                .send(windows::Message::Capture(frame, mirrored, destination))
                .is_ok()
        }) {
            state.photo = None;
            return;
        }
        #[cfg(not(windows))]
        let _ = (frame, mirrored, destination);
        state.photo = Some(Err("The camera session is no longer available.".into()));
    }
}

#[cfg(windows)]
impl Drop for CameraSession {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(commands) = &self.commands {
            let _ = commands.send(windows::Message::Stop);
        }
    }
}
