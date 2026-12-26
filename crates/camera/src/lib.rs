//! An opt-in camera preview and photo session. Frames stay in memory until a
//! caller explicitly captures a photo to a local path.

#![deny(unsafe_op_in_unsafe_fn)]

use std::path::PathBuf;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[allow(dead_code)]
mod frame;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
mod photo;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as backend;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as backend;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as backend;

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
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    commands: Option<std::sync::mpsc::Sender<backend::Message>>,
    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    stopped: Arc<AtomicBool>,
}

impl CameraSession {
    pub fn start() -> Self {
        let state = Arc::new(Mutex::new(CameraSnapshot {
            loading: true,
            ..Default::default()
        }));
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        let stopped = Arc::new(AtomicBool::new(false));
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        let commands = backend::start(&state, &stopped);
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        {
            let mut state = state.lock().unwrap();
            state.loading = false;
            state.error = Some("Open Camera is not supported on this platform.".into());
        }
        Self {
            state,
            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            commands,
            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
            stopped,
        }
    }

    pub fn snapshot(&self) -> CameraSnapshot {
        self.state.lock().unwrap().clone()
    }

    pub fn select(&self, id: &str) {
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if let Some(commands) = &self.commands {
            let _ = commands.send(backend::Message::Select(id.to_owned()));
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        let _ = id;
    }

    /// Save the frame selected by the caller, even if the preview advances
    /// while the user is choosing a destination.
    pub fn capture_frame(&self, frame: Arc<CameraFrame>, mirrored: bool, destination: PathBuf) {
        let mut state = self.state.lock().unwrap();
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        if self.commands.as_ref().is_some_and(|commands| {
            commands
                .send(backend::Message::Capture(frame, mirrored, destination))
                .is_ok()
        }) {
            state.photo = None;
            return;
        }
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        let _ = (frame, mirrored, destination);
        state.photo = Some(Err("The camera session is no longer available.".into()));
    }
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
impl Drop for CameraSession {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        if let Some(commands) = &self.commands {
            let _ = commands.send(backend::Message::Stop);
        }
    }
}
