//! Open Camera surface and controller.
//!
//! The camera backend owns capture and encoding; this module only keeps the
//! opt-in session alive while the surface is visible, converts the latest
//! preview frame into Rune pixels (mirroring on the CPU when asked), and
//! routes photo saves through the native save dialog.
//!
//! The surface mirrors the reference recording: an edge-to-edge cover-fill
//! preview, a compact translucent back button, a single bottom material bar
//! with status + Take Photo + Actions, a perspective-style 8-blade iris open
//! animation (Retro, default) or centered spinner (Minimal), and command
//! configuration (Open Animation) reached from Actions -> Configure Command.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ansa_camera::{CameraDevice, CameraFrame, CameraSession};
use ansa_snippets::PlaceholderContext;
use ansa_storage::CameraOpenAnimation;
use rune::{
    Color, Cursor, El, FileDialogOptions, FileDialogResult, Key, KeyEvent, LineCap, Pixels, Shape,
    SurfaceFit, TextEdit, TextStyle, Tx, col, el, icon, row, text, text_input,
};

use super::centered_icon;
use crate::Launcher;
use crate::features::FeatureMode;
use crate::icons::Icon;
use crate::platform_ui;
use crate::theme::{self, CAMERA_HEIGHT, CLEAR, CONTROL_RADIUS, FLOATING_FOOTER_INSET, Theme, rgb};

/// Adaptive foreground ink for a camera floating pill, chosen from the live
/// video luminance sampled locally under that pill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PillInk {
    /// Light/white foreground over a dark video region.
    Light,
    /// Dark foreground over a bright video region (also the safe initial ink
    /// before the first local luminance sample arrives).
    #[default]
    Dark,
}

/// Switch a light-ink pill to dark ink once the local video is bright enough.
/// Mid/bright video gets the light glass palette with dark ink so controls
/// never sit as white text on a pale translucent pill.
pub(crate) const PILL_DARK_INK_ABOVE: f32 = 0.42;
/// Switch a dark-ink pill back to light ink once the local video is dark enough.
pub(crate) const PILL_LIGHT_INK_BELOW: f32 = 0.24;

/// Deadband hysteresis for per-pill camera foreground contrast.
pub(crate) fn next_pill_ink(current: PillInk, luminance: f32) -> PillInk {
    if !luminance.is_finite() {
        return current;
    }
    match current {
        PillInk::Light if luminance >= PILL_DARK_INK_ABOVE => PillInk::Dark,
        PillInk::Dark if luminance <= PILL_LIGHT_INK_BELOW => PillInk::Light,
        _ => current,
    }
}

/// Eased adaptive palette transition duration per pill.
pub(crate) const PILL_TRANSITION_DURATION: Duration = Duration::from_millis(220);

/// Smoothstep easing for the per-pill adaptive color transition.
pub(crate) fn ease_pill_transition(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Continuous palette mix for one pill: `0.0` is the dark glass/light ink
/// palette and `1.0` is the light glass/dark ink palette.
#[derive(Clone, Copy, Debug)]
struct PillMix {
    value: f32,
    from: f32,
    to: f32,
    started: Instant,
    animating: bool,
    initialized: bool,
}

impl PillMix {
    fn new() -> Self {
        Self {
            value: 1.0,
            from: 1.0,
            to: 1.0,
            started: Instant::now(),
            animating: false,
            initialized: false,
        }
    }

    fn target_value(target: PillInk) -> f32 {
        match target {
            PillInk::Light => 0.0,
            PillInk::Dark => 1.0,
        }
    }

    /// Points the mix at `target`. The first sample after activation snaps
    /// immediately (no animation across loading/iris/error fallback); later
    /// target changes ease from the current interpolated palette, preserving
    /// it even when a reversal interrupts an in-flight transition.
    fn sync(&mut self, target: PillInk, now: Instant) -> bool {
        let target = Self::target_value(target);
        if !self.initialized {
            let changed = (self.value - target).abs() > 1e-4;
            self.value = target;
            self.from = target;
            self.to = target;
            self.started = now;
            self.animating = false;
            self.initialized = true;
            return changed;
        }
        if (self.to - target).abs() <= 1e-4 {
            return false;
        }
        self.from = self.value;
        self.to = target;
        self.started = now;
        self.animating = (self.from - self.to).abs() > 1e-4;
        if !self.animating {
            self.value = self.to;
        }
        true
    }

    /// Cancels and disarms the transition while adaptive controls fall back
    /// to the plain theme (loading, iris reveal or error).
    fn cancel(&mut self) -> bool {
        let was_active = self.initialized || self.animating;
        self.animating = false;
        self.initialized = false;
        was_active
    }

    fn advance(&mut self, now: Instant) -> bool {
        if !self.animating {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.started).as_secs_f32();
        let t = (elapsed / PILL_TRANSITION_DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let eased = ease_pill_transition(t);
        let next = self.from + (self.to - self.from) * eased;
        let changed = (next - self.value).abs() > 1e-5 || t >= 1.0;
        self.value = if t >= 1.0 { self.to } else { next };
        if t >= 1.0 {
            self.animating = false;
        }
        changed
    }

    fn animating(&self) -> bool {
        self.animating
    }
}

/// Result feedback for the most recent photo save attempt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PhotoFeedback {
    Saved(PathBuf),
    Failed(String),
}

/// A native save dialog request. The frame and mirror state are pinned when
/// Take Photo is pressed so preview motion or mirror toggles while the dialog
/// is open cannot change what gets saved.
#[derive(Debug)]
pub(crate) struct CameraDialogRequest {
    id: u64,
    frame: Arc<CameraFrame>,
    mirrored: bool,
}

/// Root-search state captured when Open Camera starts, restored when the
/// camera closes via Back/Esc (matching the recording's return to the
/// selected Open Camera query).
#[derive(Clone, Debug)]
pub(crate) struct CameraReturnState {
    query: String,
    selected_id: Option<String>,
    selected_index: Option<usize>,
    home_selected: usize,
}

/// Options in the Open Animation dropdown, in display order.
pub(crate) const CAMERA_ANIMATION_OPTIONS: [CameraOpenAnimation; 2] =
    [CameraOpenAnimation::Minimal, CameraOpenAnimation::Retro];

pub(crate) fn animation_label(animation: CameraOpenAnimation) -> &'static str {
    match animation {
        CameraOpenAnimation::Retro => "Retro",
        CameraOpenAnimation::Minimal => "Minimal",
    }
}

fn animation_id(animation: CameraOpenAnimation) -> &'static str {
    match animation {
        CameraOpenAnimation::Retro => "retro",
        CameraOpenAnimation::Minimal => "minimal",
    }
}

pub(crate) fn filtered_animations(query: &str) -> Vec<CameraOpenAnimation> {
    let needle = query.trim().to_ascii_lowercase();
    CAMERA_ANIMATION_OPTIONS
        .iter()
        .copied()
        .filter(|animation| {
            needle.is_empty()
                || animation_label(*animation)
                    .to_ascii_lowercase()
                    .contains(&needle)
        })
        .collect()
}

/// Command configuration state for Open Camera (Actions -> Configure Command).
#[derive(Debug)]
pub(crate) struct CameraSettingsState {
    pub(crate) animation_open: bool,
    pub(crate) animation_search: TextEdit,
    pub(crate) animation_selected: usize,
}

impl Default for CameraSettingsState {
    fn default() -> Self {
        Self {
            animation_open: false,
            animation_search: TextEdit::new(""),
            animation_selected: 0,
        }
    }
}

impl CameraSettingsState {
    fn filtered(&self) -> Vec<CameraOpenAnimation> {
        filtered_animations(&self.animation_search.text)
    }

    fn selected_animation(&self) -> Option<CameraOpenAnimation> {
        let list = self.filtered();
        if list.is_empty() {
            return None;
        }
        Some(list[self.animation_selected.min(list.len() - 1)])
    }
}

/// Development-only synthetic camera so the surface and both opening
/// animations can be inspected without touching real webcam hardware.
struct CameraFixture {
    started: Instant,
    delay: Duration,
    error: Option<String>,
    frame: Arc<CameraFrame>,
    delivered: bool,
    photo_result: Option<Result<PathBuf, String>>,
}

fn fixture_from_env() -> Option<CameraFixture> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let raw = std::env::var_os("ANSA_CAMERA_FIXTURE")?;
    let value = raw.to_string_lossy().trim().to_ascii_lowercase();
    if value.is_empty() || matches!(value.as_str(), "0" | "off" | "false" | "no") {
        return None;
    }
    let (delay, error) = match value.as_str() {
        "instant" => (Duration::from_millis(120), None),
        "error" | "denied" => (
            Duration::from_millis(650),
            Some("Camera access was denied. Allow desktop apps to access your camera.".to_owned()),
        ),
        "nocamera" | "missing" => (
            Duration::from_millis(650),
            Some("No cameras found. Connect a camera and reopen Open Camera.".to_owned()),
        ),
        _ => (Duration::from_millis(900), None),
    };
    Some(CameraFixture {
        started: Instant::now(),
        delay,
        error,
        frame: Arc::new(synthetic_frame()),
        delivered: false,
        photo_result: None,
    })
}

/// UI state and backend session for the Open Camera feature surface.
pub(crate) struct CameraUi {
    session: Option<CameraSession>,
    fixture: Option<CameraFixture>,
    animation: CameraOpenAnimation,
    pub(crate) mirror: bool,
    devices: Vec<CameraDevice>,
    selected: Option<String>,
    loading: bool,
    error: Option<String>,
    frame_source: Option<Arc<CameraFrame>>,
    pixels: Option<Arc<Pixels>>,
    pixels_mirror: bool,
    photo_pending: bool,
    pending_path: Option<PathBuf>,
    photo_feedback: Option<PhotoFeedback>,
    photo_dialog_open: bool,
    notice: Option<String>,
    opened_at: Instant,
    reveal_started: Option<Instant>,
    revealed: bool,
    opened_status_until: Option<Instant>,
    /// Per-pill foreground ink chosen from local live-frame luminance while
    /// the preview is open. Loading, iris reveal and error keep theme fallback.
    status_ink: PillInk,
    take_photo_ink: PillInk,
    actions_ink: PillInk,
    status_mix: PillMix,
    take_photo_mix: PillMix,
    actions_mix: PillMix,
    pub(crate) return_state: Option<CameraReturnState>,
}

impl CameraUi {
    pub(crate) fn start() -> Self {
        Self::start_mirrored(true)
    }

    pub(crate) fn start_mirrored(mirror: bool) -> Self {
        Self::start_mirrored_with_animation(mirror, CameraOpenAnimation::Retro)
    }

    pub(crate) fn start_with_animation(animation: CameraOpenAnimation) -> Self {
        Self::start_mirrored_with_animation(true, animation)
    }

    pub(crate) fn start_mirrored_with_animation(
        mirror: bool,
        animation: CameraOpenAnimation,
    ) -> Self {
        let fixture = fixture_from_env();
        let session = if fixture.is_none() {
            Some(CameraSession::start())
        } else {
            None
        };
        Self {
            session,
            fixture,
            animation,
            mirror,
            devices: Vec::new(),
            selected: None,
            loading: true,
            error: None,
            frame_source: None,
            pixels: None,
            pixels_mirror: mirror,
            photo_pending: false,
            pending_path: None,
            photo_feedback: None,
            photo_dialog_open: false,
            notice: None,
            opened_at: Instant::now(),
            reveal_started: None,
            revealed: false,
            opened_status_until: None,
            status_ink: PillInk::Dark,
            take_photo_ink: PillInk::Dark,
            actions_ink: PillInk::Dark,
            status_mix: PillMix::new(),
            take_photo_mix: PillMix::new(),
            actions_mix: PillMix::new(),
            return_state: None,
        }
    }

    /// Test-only synthetic camera that never touches webcam hardware.
    #[cfg(test)]
    fn test_fixture(animation: CameraOpenAnimation, delay: Duration, error: Option<&str>) -> Self {
        Self {
            session: None,
            fixture: Some(CameraFixture {
                started: Instant::now(),
                delay,
                error: error.map(str::to_owned),
                frame: Arc::new(synthetic_frame()),
                delivered: false,
                photo_result: None,
            }),
            animation,
            mirror: true,
            devices: Vec::new(),
            selected: None,
            loading: true,
            error: None,
            frame_source: None,
            pixels: None,
            pixels_mirror: true,
            photo_pending: false,
            pending_path: None,
            photo_feedback: None,
            photo_dialog_open: false,
            notice: None,
            opened_at: Instant::now(),
            reveal_started: None,
            revealed: false,
            opened_status_until: None,
            status_ink: PillInk::Dark,
            take_photo_ink: PillInk::Dark,
            actions_ink: PillInk::Dark,
            status_mix: PillMix::new(),
            take_photo_mix: PillMix::new(),
            actions_mix: PillMix::new(),
            return_state: None,
        }
    }

    /// Refreshes UI state from the backend snapshot. Returns presentation
    /// changes and an optional status-line update.
    fn poll(&mut self) -> (bool, Option<String>) {
        let now = Instant::now();
        let mut changed = false;
        let mut status = None;

        if let Some(snapshot) = self.session.as_ref().map(CameraSession::snapshot) {
            if devices_changed(&self.devices, &snapshot.devices) {
                self.devices = snapshot.devices;
                changed = true;
            }
            if self.selected != snapshot.selected {
                self.selected = snapshot.selected;
                changed = true;
            }
            if self.loading != snapshot.loading {
                self.loading = snapshot.loading;
                changed = true;
            }
            if self.error != snapshot.error {
                self.error = snapshot.error;
                changed = true;
            }

            let frame_changed = match (&self.frame_source, &snapshot.frame) {
                (Some(current), Some(next)) => !Arc::ptr_eq(current, next),
                (None, Some(_)) | (Some(_), None) => true,
                (None, None) => false,
            };
            if frame_changed || self.pixels_mirror != self.mirror {
                self.frame_source = snapshot.frame;
                self.rebuild_pixels();
                changed = true;
            }

            if self.photo_pending
                && let Some(result) = snapshot.photo
            {
                self.photo_pending = false;
                self.pending_path = None;
                match result {
                    Ok(path) => {
                        status = Some(format!("Photo saved to {}", path.display()));
                        self.photo_feedback = Some(PhotoFeedback::Saved(path));
                    }
                    Err(error) => {
                        status = Some(format!("Photo not saved: {error}"));
                        self.photo_feedback = Some(PhotoFeedback::Failed(error));
                    }
                }
                changed = true;
            }
        } else {
            let (fixture_changed, fixture_status) = self.poll_fixture(now);
            changed |= fixture_changed;
            status = fixture_status;
        }

        let has_pixels = self.pixels.is_some();
        if has_pixels && self.reveal_started.is_none() {
            self.reveal_started = Some(now);
            match self.animation {
                CameraOpenAnimation::Retro => {
                    // The green "Opened camera" footer state starts with the
                    // iris reveal and is transient.
                    self.opened_status_until = Some(now + OPENED_STATUS_DURATION);
                }
                CameraOpenAnimation::Minimal => {
                    self.revealed = true;
                }
            }
            changed = true;
        }

        match self.animation {
            CameraOpenAnimation::Retro => {
                if let Some(started) = self.reveal_started {
                    if !self.revealed {
                        if now.saturating_duration_since(started) >= RETRO_REVEAL_DURATION {
                            self.revealed = true;
                        }
                        changed = true;
                    }
                } else if self.spinner_active() {
                    // Advance the footer loading spinner.
                    changed = true;
                }
            }
            CameraOpenAnimation::Minimal => {
                if has_pixels && !self.revealed {
                    self.revealed = true;
                    changed = true;
                }
                if self.spinner_active() {
                    // Advance the centered loading spinner.
                    changed = true;
                }
            }
        }
        if self.opened_status_until.is_some_and(|until| now >= until) {
            self.opened_status_until = None;
            changed = true;
        }
        if self.refresh_pill_inks(now) {
            changed = true;
        }
        if self.advance_pill_animations(now) {
            changed = true;
        }

        (changed, status)
    }

    fn poll_fixture(&mut self, now: Instant) -> (bool, Option<String>) {
        let mut changed = false;
        let mut status = None;
        let Some(fixture) = self.fixture.as_ref() else {
            return (false, None);
        };
        let elapsed = now.saturating_duration_since(fixture.started);
        let due = !fixture.delivered && elapsed >= fixture.delay;
        if due {
            let fixture = self.fixture.as_mut().expect("fixture checked");
            fixture.delivered = true;
            let error = fixture.error.clone();
            let frame = fixture.frame.clone();
            if let Some(error) = error {
                self.devices.clear();
                self.selected = None;
                self.loading = false;
                self.error = Some(error);
            } else {
                self.devices = vec![CameraDevice {
                    id: "synthetic".to_owned(),
                    name: "Synthetic Camera".to_owned(),
                }];
                self.selected = Some("synthetic".to_owned());
                self.loading = false;
                self.frame_source = Some(frame);
                self.rebuild_pixels();
            }
            changed = true;
        }
        let photo_result = self
            .fixture
            .as_mut()
            .and_then(|fixture| fixture.photo_result.take());
        if let Some(result) = photo_result {
            self.photo_pending = false;
            self.pending_path = None;
            match result {
                Ok(path) => {
                    status = Some(format!("Photo saved to {}", path.display()));
                    self.photo_feedback = Some(PhotoFeedback::Saved(path));
                }
                Err(error) => {
                    status = Some(format!("Photo not saved: {error}"));
                    self.photo_feedback = Some(PhotoFeedback::Failed(error));
                }
            }
            changed = true;
        }
        (changed, status)
    }

    fn rebuild_pixels(&mut self) {
        self.pixels_mirror = self.mirror;
        self.pixels = self
            .frame_source
            .as_ref()
            .and_then(|frame| frame_pixels(frame, self.mirror));
    }

    fn toggle_mirror(&mut self) -> bool {
        self.mirror = !self.mirror;
        self.rebuild_pixels();
        let now = Instant::now();
        let _ = self.refresh_pill_inks(now);
        let _ = self.advance_pill_animations(now);
        self.mirror
    }

    fn request_select(&self, id: &str) {
        if let Some(session) = self.session.as_ref() {
            session.select(id);
        }
    }

    pub(crate) fn select_index(&mut self, index: usize) {
        if let Some(device) = self.devices.get(index).cloned() {
            self.request_select(&device.id);
            self.selected = Some(device.id);
        }
    }

    pub(crate) fn retry_target(&self) -> Option<String> {
        self.selected
            .clone()
            .or_else(|| self.devices.first().map(|device| device.id.clone()))
    }

    pub(crate) fn cycle(&mut self, delta: i32) -> Option<String> {
        if self.devices.is_empty() {
            return None;
        }
        let len = self.devices.len();
        let current = self
            .selected
            .as_deref()
            .and_then(|selected| self.devices.iter().position(|device| device.id == selected));
        let next = if len == 1 {
            // Re-selecting the only camera retries a stopped preview.
            if self.error.is_some() { 0 } else { return None }
        } else {
            match current {
                Some(index) => {
                    (index as i64 + if delta < 0 { -1 } else { 1 }).rem_euclid(len as i64) as usize
                }
                None => {
                    if delta < 0 {
                        len - 1
                    } else {
                        0
                    }
                }
            }
        };
        let device = self.devices[next].clone();
        if let Some(session) = self.session.as_ref() {
            session.select(&device.id);
        }
        self.selected = Some(device.id);
        Some(device.name)
    }

    pub(crate) fn devices(&self) -> &[CameraDevice] {
        &self.devices
    }

    pub(crate) fn selected_id(&self) -> Option<&str> {
        self.selected.as_deref()
    }

    pub(crate) fn device_count(&self) -> usize {
        self.devices.len()
    }

    pub(crate) fn mirror_enabled(&self) -> bool {
        self.mirror
    }

    pub(crate) fn has_error(&self) -> bool {
        self.error.is_some()
    }

    pub(crate) fn can_retry(&self) -> bool {
        if self.photo_pending || self.loading {
            return false;
        }
        match self.error.as_deref() {
            Some(error) => camera_supports_retry(error),
            None => self.devices.is_empty() && self.frame_source.is_none(),
        }
    }

    pub(crate) fn has_saved_photo(&self) -> bool {
        matches!(self.photo_feedback, Some(PhotoFeedback::Saved(_)))
    }

    pub(crate) fn dialog_open(&self) -> bool {
        self.photo_dialog_open
    }

    pub(crate) fn selected_name(&self) -> Option<String> {
        let selected = self.selected.as_deref()?;
        self.devices
            .iter()
            .find(|device| device.id == selected)
            .map(|device| device.name.clone())
    }

    pub(crate) fn saved_photo_path(&self) -> Option<&Path> {
        match &self.photo_feedback {
            Some(PhotoFeedback::Saved(path)) => Some(path),
            _ => None,
        }
    }

    /// Whether the opening stage is still waiting for a first frame.
    fn spinner_active(&self) -> bool {
        self.pixels.is_none() && self.error.is_none() && (self.loading || !self.devices.is_empty())
    }

    pub(crate) fn needs_fast_tick(&self) -> bool {
        self.spinner_active()
            || (self.animation == CameraOpenAnimation::Retro
                && self.reveal_started.is_some()
                && !self.revealed)
            || self.status_mix.animating()
            || self.take_photo_mix.animating()
            || self.actions_mix.animating()
    }

    fn show_retro_loading(&self) -> bool {
        self.animation == CameraOpenAnimation::Retro && self.spinner_active()
    }

    fn show_opened_status(&self) -> bool {
        self.animation == CameraOpenAnimation::Retro
            && self.reveal_started.is_some()
            && self.error.is_none()
            && self
                .opened_status_until
                .is_some_and(|until| Instant::now() < until)
    }

    fn spinner_phase(&self) -> f32 {
        (self.opened_at.elapsed().as_secs_f32() / SPINNER_PERIOD_SECS).fract()
    }

    /// Adaptive contrast applies only once the live preview is open with no
    /// error; loading, iris reveal and error states keep theme fallback.
    fn adaptive_ink_active(&self) -> bool {
        self.pixels.is_some() && self.revealed && self.error.is_none()
    }

    /// Current interpolated adaptive palette mix (`0.0` dark glass/light ink,
    /// `1.0` light glass/dark ink), or `None` for theme fallback.
    pub(crate) fn status_foreground(&self) -> Option<f32> {
        self.adaptive_ink_active().then_some(self.status_mix.value)
    }

    pub(crate) fn take_photo_foreground(&self) -> Option<f32> {
        self.adaptive_ink_active()
            .then_some(self.take_photo_mix.value)
    }

    pub(crate) fn actions_foreground(&self) -> Option<f32> {
        self.adaptive_ink_active().then_some(self.actions_mix.value)
    }

    fn pill_rects(&self) -> CameraPillRects {
        camera_pill_sample_rects(status_pill_estimate_width(
            self.show_opened_status(),
            self.show_retro_loading(),
        ))
    }

    fn refresh_pill_inks(&mut self, now: Instant) -> bool {
        if !self.adaptive_ink_active() {
            // Loading, Retro iris reveal and error keep theme fallback; cancel
            // any pending transition so it neither animates nor wakes the loop.
            let mut changed = false;
            changed |= self.status_mix.cancel();
            changed |= self.take_photo_mix.cancel();
            changed |= self.actions_mix.cancel();
            return changed;
        }
        let Some(frame) = self.frame_source.clone() else {
            return false;
        };
        let rects = self.pill_rects();
        let luma = |rect: [f32; 4]| {
            sample_region_luminance(&frame, self.mirror, theme::WIDTH, CAMERA_HEIGHT, rect)
        };
        let mut changed = false;
        let next_status = luma(rects.status)
            .map(|value| next_pill_ink(self.status_ink, value))
            .unwrap_or(self.status_ink);
        if next_status != self.status_ink {
            self.status_ink = next_status;
            changed = true;
        }
        changed |= self.status_mix.sync(self.status_ink, now);

        let next_take = luma(rects.take_photo)
            .map(|value| next_pill_ink(self.take_photo_ink, value))
            .unwrap_or(self.take_photo_ink);
        if next_take != self.take_photo_ink {
            self.take_photo_ink = next_take;
            changed = true;
        }
        changed |= self.take_photo_mix.sync(self.take_photo_ink, now);

        let next_actions = luma(rects.actions)
            .map(|value| next_pill_ink(self.actions_ink, value))
            .unwrap_or(self.actions_ink);
        if next_actions != self.actions_ink {
            self.actions_ink = next_actions;
            changed = true;
        }
        changed |= self.actions_mix.sync(self.actions_ink, now);
        changed
    }

    fn advance_pill_animations(&mut self, now: Instant) -> bool {
        if !self.adaptive_ink_active() {
            return false;
        }
        let mut changed = false;
        changed |= self.status_mix.advance(now);
        changed |= self.take_photo_mix.advance(now);
        changed |= self.actions_mix.advance(now);
        changed
    }

    /// Black exposure scrim alpha over the video feed during the Retro
    /// opening (fades from near-black to clear over ~220 ms). Only the feed is
    /// affected; controls render above it untouched.
    fn retro_exposure_overlay(&self) -> Option<f32> {
        if self.animation != CameraOpenAnimation::Retro
            || self.pixels.is_none()
            || self.error.is_some()
        {
            return None;
        }
        let started = self.reveal_started?;
        let progress = retro_exposure_progress(started.elapsed().as_secs_f32());
        (progress < 0.999).then_some((1.0 - progress).clamp(0.0, 1.0))
    }

    /// Apothem of the closed iris hole for the current frame, or `None` when
    /// no iris mask should paint.
    fn iris_apothem(&self) -> Option<f32> {
        if self.animation != CameraOpenAnimation::Retro {
            return None;
        }
        if self.pixels.is_none() {
            if self.error.is_some() {
                return None;
            }
            if !self.loading && self.devices.is_empty() {
                return None;
            }
            return Some(0.0);
        }
        if self.revealed {
            return None;
        }
        let started = self.reveal_started?;
        let progress = retro_reveal_progress(started.elapsed().as_secs_f32());
        if progress >= 1.0 {
            return None;
        }
        Some(iris_max_apothem(theme::WIDTH, CAMERA_HEIGHT) * progress)
    }
}

impl fmt::Debug for CameraUi {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CameraUi")
            .field("animation", &self.animation)
            .field("mirror", &self.mirror)
            .field("devices", &self.devices.len())
            .field("selected", &self.selected)
            .field("loading", &self.loading)
            .field("error", &self.error)
            .field("has_pixels", &self.pixels.is_some())
            .field("revealed", &self.revealed)
            .field("photo_pending", &self.photo_pending)
            .field("photo_feedback", &self.photo_feedback)
            .finish()
    }
}

fn devices_changed(current: &[CameraDevice], next: &[CameraDevice]) -> bool {
    current.len() != next.len()
        || current
            .iter()
            .zip(next)
            .any(|(left, right)| left.id != right.id || left.name != right.name)
}

fn frame_pixels(frame: &CameraFrame, mirrored: bool) -> Option<Arc<Pixels>> {
    let width = frame.width as usize;
    let height = frame.height as usize;
    if width == 0 || height == 0 {
        return None;
    }
    let expected = width.checked_mul(height)?.checked_mul(4)?;
    if frame.rgba.len() != expected {
        return None;
    }
    let rgba = if mirrored {
        flip_rgba_horizontal(width, height, &frame.rgba)?
    } else {
        frame.rgba.clone()
    };
    Some(Arc::new(Pixels::from_rgba(frame.width, frame.height, rgba)))
}

/// Flips tightly packed RGBA rows left-to-right without changing alpha.
fn flip_rgba_horizontal(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 {
        return None;
    }
    let stride = width.checked_mul(4)?;
    if rgba.len() != stride.checked_mul(height)? {
        return None;
    }
    let mut flipped = vec![0u8; rgba.len()];
    for (source, target) in rgba
        .chunks_exact(stride)
        .zip(flipped.chunks_exact_mut(stride))
    {
        for pixel in 0..width {
            let from = pixel * 4;
            let to = (width - 1 - pixel) * 4;
            target[to..to + 4].copy_from_slice(&source[from..from + 4]);
        }
    }
    Some(flipped)
}

fn photo_file_stem(epoch_seconds: u64) -> String {
    let context = PlaceholderContext::new(epoch_seconds);
    let time = context.time().replace(':', "-");
    format!("ansa-camera-{}-{time}", context.date())
}

fn unique_photo_path(directory: &Path, epoch_seconds: u64) -> PathBuf {
    let stem = photo_file_stem(epoch_seconds);
    let mut path = directory.join(format!("{stem}.png"));
    let mut suffix = 2u32;
    while path.exists() {
        path = directory.join(format!("{stem}-{suffix}.png"));
        suffix = suffix.saturating_add(1);
    }
    path
}

fn pictures_directory() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let Some(home) = home else {
        return std::env::temp_dir();
    };
    let pictures = home.join("Pictures");
    if pictures.is_dir() {
        return pictures;
    }
    if let Some(one_drive) = std::env::var_os("OneDrive")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
    {
        let one_drive_pictures = one_drive.join("Pictures");
        if one_drive_pictures.is_dir() {
            return one_drive_pictures;
        }
    }
    home
}

fn normalize_photo_path(mut path: PathBuf) -> PathBuf {
    let png = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !png {
        path.set_extension("png");
    }
    path
}

fn display_file_name(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("photo.png")
        .to_owned()
}

fn save_frame_png(frame: &CameraFrame, mirrored: bool, path: &Path) -> Result<(), String> {
    let width = frame.width as usize;
    let height = frame.height as usize;
    let rgba = if mirrored {
        flip_rgba_horizontal(width, height, &frame.rgba)
            .ok_or_else(|| "The frame could not be mirrored.".to_owned())?
    } else {
        frame.rgba.clone()
    };
    let image = image::RgbaImage::from_raw(frame.width, frame.height, rgba)
        .ok_or_else(|| "The frame could not be encoded.".to_owned())?;
    image.save(path).map_err(|error| error.to_string())
}

fn camera_error_title(error: &str) -> &'static str {
    let lower = error.to_ascii_lowercase();
    if lower.contains("no camera") {
        "No camera found"
    } else if lower.contains("available on windows") || lower.contains("unsupported") {
        "Camera unavailable"
    } else if lower.contains("denied") || lower.contains("access") {
        "Camera access denied"
    } else if lower.contains("stopped sending") || lower.contains("stopped") {
        "Camera preview stopped"
    } else {
        "Camera unavailable"
    }
}

fn camera_supports_retry(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    !(lower.contains("available on windows") || lower.contains("unsupported"))
}

impl Launcher {
    /// Explicit opt-in entry point for the camera surface.
    pub(crate) fn open_camera(&mut self, tx: &mut Tx) {
        if self.camera_active() {
            return;
        }
        if self.local.mode.is_some() {
            self.leave_feature_mode();
        }
        let query_empty = self.query.text.trim().is_empty();
        let return_state = CameraReturnState {
            query: self.query.text.clone(),
            selected_id: (!query_empty)
                .then(|| {
                    self.engine
                        .selected()
                        .map(|command| command.id.as_str().to_owned())
                })
                .flatten(),
            selected_index: (!query_empty)
                .then(|| self.engine.selected_index())
                .flatten(),
            home_selected: self.home_selected,
        };
        self.close_quick_look();
        self.panel = None;
        self.detail = None;
        self.local.form = None;
        self.local.feature_menu = None;
        self.local.clipboard_menu = None;
        self.local.clipboard_type_open = false;
        self.query = rune::TextEdit::new("");
        self.query.focused = false;
        self.feature_edit = rune::TextEdit::new("");
        self.engine.set_query("");
        self.emoji_query = None;
        let animation = self.home.preferences.camera_open_animation;
        let mut camera = CameraUi::start_with_animation(animation);
        camera.return_state = Some(return_state);
        self.local.mode = Some(FeatureMode::Camera(camera));
        self.status = "Camera · Opening camera".to_owned();
        self.sync_window_height(tx);
    }

    pub(crate) fn camera_active(&self) -> bool {
        matches!(self.local.mode, Some(FeatureMode::Camera(_)))
    }

    /// Stops the camera and leaves camera mode whenever the launcher hides.
    pub(crate) fn leave_camera_on_hide(&mut self) {
        if !self.camera_active() {
            return;
        }
        // Dropping FeatureMode::Camera drops its CameraSession, which sends
        // the backend Stop message and releases the camera device. Any pending
        // save-dialog request is invalidated by leave_feature_mode as well.
        self.leave_feature_mode();
        self.panel = None;
        self.camera_dialog = None;
        self.feature_edit = rune::TextEdit::new("");
        self.query = rune::TextEdit::new("");
        self.query.focused = true;
        self.engine.set_query("");
        self.status = "Camera closed".to_owned();
    }

    /// Closes the camera from its Back button or Esc and restores the search
    /// that opened it (query text selected, Open Camera still highlighted).
    pub(crate) fn close_camera(&mut self, tx: &mut Tx) {
        let Some(FeatureMode::Camera(mode)) = self.local.mode.as_ref() else {
            return;
        };
        let return_state = mode.return_state.clone();
        self.close_quick_look();
        self.leave_feature_mode();
        self.panel = None;
        self.camera_dialog = None;
        self.feature_edit = rune::TextEdit::new("");
        self.emoji_query = None;
        if let Some(state) = return_state {
            self.query = rune::TextEdit::new(state.query.clone());
            self.query.focused = true;
            self.query.set_selection(0, state.query.len());
            let token = self.engine.set_query(&state.query);
            self.refresh_provider_results(token);
            self.engine.clear_selection();
            let max_results = crate::views::launcher::MAX_SEARCH_RESULTS;
            let restored = state.selected_id.as_deref().and_then(|id| {
                self.engine
                    .results()
                    .iter()
                    .take(max_results)
                    .position(|command| command.id.as_str() == id)
            });
            let index = restored.or_else(|| {
                let count = self.engine.results().len().min(max_results);
                state.selected_index.filter(|index| *index < count)
            });
            if let Some(index) = index {
                self.engine.select_index(index);
            }
            self.home_selected = state.home_selected;
        } else {
            self.query = rune::TextEdit::new("");
            self.query.focused = true;
            self.engine.set_query("");
        }
        self.status = "Camera closed".to_owned();
        tx.focus("search", false);
        self.sync_window_height(tx);
    }

    pub(crate) fn camera_can_retry(&self) -> bool {
        matches!(
            self.local.mode.as_ref(),
            Some(FeatureMode::Camera(mode)) if mode.can_retry()
        )
    }

    pub(crate) fn camera_needs_fast_tick(&self) -> bool {
        matches!(
            self.local.mode.as_ref(),
            Some(FeatureMode::Camera(mode)) if mode.needs_fast_tick()
        )
    }

    pub(crate) fn poll_camera(&mut self) -> bool {
        let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() else {
            return false;
        };
        let (changed, status) = mode.poll();
        if let Some(status) = status {
            self.status = status;
        }
        changed
    }

    pub(crate) fn camera_select(&mut self, id: &str) {
        let name = {
            let Some(FeatureMode::Camera(mode)) = self.local.mode.as_ref() else {
                return;
            };
            if mode.photo_pending {
                return;
            }
            mode.request_select(id);
            mode.devices
                .iter()
                .find(|device| device.id == id)
                .map(|device| device.name.clone())
        };
        if let Some(name) = name {
            self.status = format!("Switching camera to {name}");
        }
    }

    pub(crate) fn camera_select_index(&mut self, index: usize) {
        let device = match self.local.mode.as_ref() {
            Some(FeatureMode::Camera(mode)) if !mode.photo_pending => {
                mode.devices.get(index).cloned()
            }
            _ => None,
        };
        if let Some(device) = device {
            self.camera_select(&device.id);
        }
    }

    pub(crate) fn camera_cycle(&mut self, delta: i32) {
        let mut status = None;
        if let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() {
            if mode.photo_pending {
                return;
            }
            match mode.cycle(delta) {
                Some(name) => status = Some(format!("Switching camera to {name}")),
                None if mode.device_count() == 1 && !mode.has_error() => {
                    status = Some("Only one camera is connected".to_owned());
                }
                None => {}
            }
        }
        if let Some(status) = status {
            self.status = status;
        }
    }

    pub(crate) fn camera_toggle_mirror(&mut self) {
        let mirrored = match self.local.mode.as_mut() {
            Some(FeatureMode::Camera(mode)) => mode.toggle_mirror(),
            _ => return,
        };
        self.status = format!("Mirror video {}", if mirrored { "on" } else { "off" });
    }

    pub(crate) fn camera_retry(&mut self) {
        let Some(FeatureMode::Camera(mode)) = self.local.mode.as_ref() else {
            return;
        };
        if !mode.can_retry() {
            return;
        }
        // Re-select through the existing session when possible: the backend
        // worker closes and reopens the device in order, so a stopped stream
        // cannot race a freshly spawned session for the same camera.
        if let Some(id) = mode.retry_target() {
            mode.request_select(&id);
            self.status = "Camera · Retrying preview".to_owned();
            return;
        }
        // A session that found no devices holds no camera open. Drop it before
        // starting a new session so it can re-enumerate hardware cleanly.
        let Some(previous) = self.local.mode.take() else {
            return;
        };
        let (mirror, keep_feedback, return_state, animation) = match &previous {
            FeatureMode::Camera(mode) => (
                mode.mirror,
                if mode.photo_pending {
                    None
                } else {
                    mode.photo_feedback.clone()
                },
                mode.return_state.clone(),
                mode.animation,
            ),
            _ => return,
        };
        drop(previous);
        let mut next = CameraUi::start_mirrored_with_animation(mirror, animation);
        next.photo_feedback = keep_feedback;
        next.return_state = return_state;
        self.local.mode = Some(FeatureMode::Camera(next));
        self.status = "Camera · Opening camera".to_owned();
    }

    pub(crate) fn camera_take_photo(&mut self, tx: &mut Tx) {
        let mut status = None;
        let mut open_request = None;
        if self.camera_dialog.is_some() {
            return;
        }
        if let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() {
            if mode.photo_dialog_open || mode.photo_pending {
                return;
            }
            mode.notice = None;
            if let Some(frame) = mode.frame_source.clone().filter(|_| mode.pixels.is_some()) {
                let mirrored = mode.mirror;
                let directory = pictures_directory();
                let default_path = unique_photo_path(&directory, crate::features::unix_now());
                let file_name = display_file_name(&default_path);
                let options = FileDialogOptions {
                    title: "Save Photo".to_owned(),
                    directory: Some(directory),
                    file_name: Some(file_name),
                    filters: vec![("PNG image".to_owned(), vec!["png".to_owned()])],
                    add_to_recent: true,
                    confirm_label: Some("Save".to_owned()),
                    ..Default::default()
                };
                mode.photo_dialog_open = true;
                open_request = Some((frame, mirrored, options));
            } else {
                let message = match mode.error.clone() {
                    Some(error) => format!("Camera unavailable: {error}"),
                    None => "Wait for the camera preview before taking a photo.".to_owned(),
                };
                mode.photo_feedback = Some(PhotoFeedback::Failed(message.clone()));
                status = Some(format!("Photo not saved: {message}"));
            }
        }
        if let Some(status) = status {
            self.status = status;
        }
        let Some((frame, mirrored, options)) = open_request else {
            return;
        };
        self.next_camera_dialog_id = self.next_camera_dialog_id.wrapping_add(1);
        let request_id = self.next_camera_dialog_id;
        self.camera_dialog = Some(CameraDialogRequest {
            id: request_id,
            frame,
            mirrored,
        });
        // Keep focus-loss dismissal from hiding the launcher (and dropping the
        // camera) while the native save dialog owns focus.
        self.suppress_focus_dismiss = true;
        tx.save_file(options, move |s: &mut Launcher, result, _tx| {
            s.camera_finish_save_dialog(request_id, result);
        });
    }

    fn camera_finish_save_dialog(&mut self, request_id: u64, result: FileDialogResult) {
        // Ignore stale callbacks from a dialog that was superseded after a
        // hide/reopen cycle; they must not clear a newer dialog's suppression.
        if !self
            .camera_dialog
            .as_ref()
            .is_some_and(|request| request.id == request_id)
        {
            return;
        }
        let Some(request) = self.camera_dialog.take() else {
            return;
        };
        self.suppress_focus_dismiss = false;
        let mut status = None;
        let mut captured = false;
        if let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() {
            mode.photo_dialog_open = false;
            match result {
                Ok(Some(path)) => {
                    let path = normalize_photo_path(path);
                    if path.exists() {
                        let message =
                            "That file already exists. Choose a different name to save the photo."
                                .to_owned();
                        mode.photo_feedback = Some(PhotoFeedback::Failed(message.clone()));
                        status = Some(format!("Photo not saved: {message}"));
                    } else {
                        mode.photo_pending = true;
                        mode.pending_path = Some(path.clone());
                        mode.photo_feedback = None;
                        if let Some(session) = mode.session.as_ref() {
                            session.capture_frame(request.frame, request.mirrored, path.clone());
                        } else if let Some(fixture) = mode.fixture.as_mut() {
                            fixture.photo_result = Some(
                                save_frame_png(&request.frame, request.mirrored, &path)
                                    .map(|()| path.clone()),
                            );
                        } else {
                            mode.photo_pending = false;
                            mode.pending_path = None;
                            let message = "The camera session is no longer available.".to_owned();
                            mode.photo_feedback = Some(PhotoFeedback::Failed(message.clone()));
                            status = Some(format!("Photo not saved: {message}"));
                        }
                        if status.is_none() {
                            status = Some(format!("Saving photo to {}", path.display()));
                            captured = true;
                        }
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    let message = error.to_string();
                    mode.photo_feedback = Some(PhotoFeedback::Failed(message.clone()));
                    status = Some(format!("Save dialog failed: {message}"));
                }
            }
        }
        if let Some(status) = status {
            self.status = status;
        }
        if captured {
            // A capture request can fail immediately when the session has
            // stopped; pick that up before the next paint.
            let _ = self.poll_camera();
        }
    }

    pub(crate) fn camera_open_photo(&mut self) {
        let Some(path) = self.camera_saved_photo_path() else {
            return;
        };
        match ansa_platform_api::open_path(&path.to_string_lossy()) {
            Ok(()) => {
                if let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() {
                    mode.notice = None;
                }
                self.status = "Opened photo".to_owned();
            }
            Err(error) => {
                let message = format!("Could not open photo: {error}");
                if let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() {
                    mode.notice = Some(message.clone());
                }
                self.status = message;
            }
        }
    }

    pub(crate) fn camera_reveal_photo(&mut self) {
        let Some(path) = self.camera_saved_photo_path() else {
            return;
        };
        match ansa_platform_api::reveal_in_file_manager(&path.to_string_lossy()) {
            Ok(()) => {
                if let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() {
                    mode.notice = None;
                }
                self.status = "Showed photo in File Explorer".to_owned();
            }
            Err(error) => {
                let message = format!("Could not show photo in File Explorer: {error}");
                if let Some(FeatureMode::Camera(mode)) = self.local.mode.as_mut() {
                    mode.notice = Some(message.clone());
                }
                self.status = message;
            }
        }
    }

    fn camera_saved_photo_path(&self) -> Option<PathBuf> {
        match &self.local.mode {
            Some(FeatureMode::Camera(mode)) => mode.saved_photo_path().map(Path::to_path_buf),
            _ => None,
        }
    }

    /// Opens the native Settings window on the Extensions tab with Open Camera
    /// selected (Actions -> Configure Command).
    pub(crate) fn open_camera_settings(&mut self, tx: &mut Tx) {
        if self.camera_active() {
            return;
        }
        self.close_quick_look();
        self.panel = None;
        self.detail = None;
        self.open_settings_for_command(crate::daily::CAMERA_COMMAND_ID, tx);
    }

    pub(crate) fn open_camera_animation_menu(&mut self, tx: &mut Tx) {
        let current = self.home.preferences.camera_open_animation;
        let state = &mut self.settings.camera_animation;
        state.animation_open = true;
        state.animation_search = TextEdit::new("");
        state.animation_selected = CAMERA_ANIMATION_OPTIONS
            .iter()
            .position(|animation| *animation == current)
            .unwrap_or(0);
        tx.focus("camera-animation-search", false);
    }

    pub(crate) fn close_camera_animation_menu(&mut self, tx: &mut Tx) {
        let state = &mut self.settings.camera_animation;
        state.animation_open = false;
        state.animation_search = TextEdit::new("");
        tx.focus("camera-animation-combo", false);
    }

    pub(crate) fn toggle_camera_animation_menu(&mut self, tx: &mut Tx) {
        if self.settings.camera_animation.animation_open {
            self.close_camera_animation_menu(tx);
        } else {
            self.open_camera_animation_menu(tx);
        }
    }

    pub(crate) fn set_camera_open_animation(&mut self, animation: CameraOpenAnimation) {
        let changed = self.home.preferences.camera_open_animation != animation;
        self.home.preferences.camera_open_animation = animation;
        if changed {
            self.save_launcher_preferences();
        }
        let state = &mut self.settings.camera_animation;
        state.animation_open = false;
        state.animation_search = TextEdit::new("");
        self.status = format!("Open Animation: {}", animation_label(animation));
    }
}

/// Keyboard handling for the Extensions tab's Open Camera details and its
/// command list. Text keys pass through to the animation search field while
/// the dropdown is open.
pub(crate) fn camera_settings_key(s: &mut Launcher, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.settings.section != crate::settings::EXTENSIONS_SECTION_INDEX {
        return false;
    }
    if s.settings.camera_animation.animation_open {
        match &ev.key {
            Key::Escape => {
                s.close_camera_animation_menu(tx);
                true
            }
            Key::Up => {
                let state = &mut s.settings.camera_animation;
                let len = state.filtered().len();
                if len > 0 {
                    state.animation_selected = state.animation_selected.min(len - 1);
                    state.animation_selected = state.animation_selected.saturating_sub(1);
                }
                true
            }
            Key::Down => {
                let state = &mut s.settings.camera_animation;
                let len = state.filtered().len();
                if len > 0 {
                    state.animation_selected = (state.animation_selected + 1).min(len - 1);
                }
                true
            }
            Key::Enter => {
                if let Some(animation) = s.settings.camera_animation.selected_animation() {
                    s.set_camera_open_animation(animation);
                    tx.focus("camera-animation-combo", false);
                }
                true
            }
            _ => false,
        }
    } else {
        match &ev.key {
            Key::Up => {
                navigate_extension_command(s, -1, tx);
                true
            }
            Key::Down => {
                navigate_extension_command(s, 1, tx);
                true
            }
            Key::Enter
                if crate::views::settings::resolved_extension_command_id(s).as_deref()
                    == Some(crate::daily::CAMERA_COMMAND_ID) =>
            {
                s.open_camera_animation_menu(tx);
                true
            }
            _ => false,
        }
    }
}

fn navigate_extension_command(s: &mut Launcher, delta: i32, tx: &mut Tx) {
    let commands = crate::views::settings::extension_commands(s);
    if commands.is_empty() {
        return;
    }
    let current = crate::views::settings::resolved_extension_command_id(s)
        .and_then(|id| {
            commands
                .iter()
                .position(|command| command.id.as_str() == id)
        })
        .unwrap_or(0) as i64;
    let next = (current + i64::from(delta)).clamp(0, commands.len() as i64 - 1) as usize;
    let id = commands[next].id.as_str().to_owned();
    s.settings.selected_command = Some(id.clone());
    s.settings.camera_animation = CameraSettingsState::default();
    tx.scroll_into_view_in(
        "settings-extension-list",
        format!("settings-extension-row-{id}"),
    );
}

// ---------------------------------------------------------------------------
// Adaptive camera pill foreground sampling
// ---------------------------------------------------------------------------

/// Sample rectangles in camera-surface coordinates under each floating pill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CameraPillRects {
    pub(crate) status: [f32; 4],
    pub(crate) take_photo: [f32; 4],
    pub(crate) actions: [f32; 4],
}

const CAMERA_PILL_HEIGHT: f32 = 36.0;
const CAMERA_PILL_GAP: f32 = 8.0;

fn pill_keycap_estimate_width(label: &str) -> f32 {
    (10.0 + 6.0 * label.chars().count() as f32).max(20.0)
}

fn actions_pill_estimate_width() -> f32 {
    let keys = platform_ui::action_keycaps();
    24.0 + 6.2 * "Actions".chars().count() as f32
        + 7.0
        + pill_keycap_estimate_width(keys[0])
        + 4.0
        + pill_keycap_estimate_width(keys[1])
}

fn take_photo_pill_estimate_width() -> f32 {
    24.0 + 6.2 * "Take Photo".chars().count() as f32
        + 7.0
        + pill_keycap_estimate_width(platform_ui::enter_key())
}

fn status_pill_estimate_width(opened: bool, retro_loading: bool) -> f32 {
    if opened {
        24.0 + 6.0 + 7.0 + 6.6 * "Opened camera".chars().count() as f32
    } else if retro_loading {
        24.0 + 14.0 + 7.0 + 6.6 * "Opening camera".chars().count() as f32
    } else {
        24.0 + 18.0 + 7.0 + 6.6 * "Open Camera".chars().count() as f32
    }
}

/// Approximate pill sample rectangles for the given status pill width, using
/// the exact pill insets/height/gap so each pill is sampled independently
/// (including the two adjacent right-side pills).
pub(crate) fn camera_pill_sample_rects(status_width: f32) -> CameraPillRects {
    let y = CAMERA_HEIGHT - FLOATING_FOOTER_INSET - CAMERA_PILL_HEIGHT;
    let actions_width = actions_pill_estimate_width();
    let actions_x = theme::WIDTH - FLOATING_FOOTER_INSET - actions_width;
    let take_width = take_photo_pill_estimate_width();
    let take_x = actions_x - CAMERA_PILL_GAP - take_width;
    CameraPillRects {
        status: [
            FLOATING_FOOTER_INSET,
            y,
            status_width.max(1.0),
            CAMERA_PILL_HEIGHT,
        ],
        take_photo: [take_x, y, take_width, CAMERA_PILL_HEIGHT],
        actions: [actions_x, y, actions_width, CAMERA_PILL_HEIGHT],
    }
}

/// Maps a point in camera-surface points to the displayed source pixel,
/// accounting for cover-fit cropping and the current horizontal mirror.
pub(crate) fn cover_source_pixel(
    frame_width: u32,
    frame_height: u32,
    surface_width: f32,
    surface_height: f32,
    mirrored: bool,
    screen: [f32; 2],
) -> Option<(u32, u32)> {
    if frame_width == 0 || frame_height == 0 || surface_width <= 0.0 || surface_height <= 0.0 {
        return None;
    }
    let fw = frame_width as f32;
    let fh = frame_height as f32;
    let scale = (surface_width / fw).max(surface_height / fh);
    let displayed_width = fw * scale;
    let displayed_height = fh * scale;
    let offset_x = (displayed_width - surface_width) * 0.5;
    let offset_y = (displayed_height - surface_height) * 0.5;
    let x = ((screen[0] + offset_x) / scale).clamp(0.0, fw - 1.0);
    let y = ((screen[1] + offset_y) / scale).clamp(0.0, fh - 1.0);
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let source_x = if mirrored { fw - 1.0 - x } else { x };
    Some((
        source_x.round().clamp(0.0, fw - 1.0) as u32,
        y.round().clamp(0.0, fh - 1.0) as u32,
    ))
}

fn srgb_luminance(r: u8, g: u8, b: u8) -> f32 {
    (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0
}

/// Average sRGB luminance of the live frame region visible under `rect`,
/// mapped through the same cover-fit crop and mirror used to paint the frame.
pub(crate) fn sample_region_luminance(
    frame: &CameraFrame,
    mirrored: bool,
    surface_width: f32,
    surface_height: f32,
    rect: [f32; 4],
) -> Option<f32> {
    if frame.width == 0 || frame.height == 0 || rect[2] <= 0.0 || rect[3] <= 0.0 {
        return None;
    }
    let expected = (frame.width as usize)
        .checked_mul(frame.height as usize)?
        .checked_mul(4)?;
    if frame.rgba.len() != expected {
        return None;
    }
    const COLUMNS: usize = 16;
    const ROWS: usize = 6;
    let mut sum = 0.0;
    let mut count = 0usize;
    for row in 0..ROWS {
        let fy = (row as f32 + 0.5) / ROWS as f32;
        let sy = rect[1] + fy * rect[3];
        for column in 0..COLUMNS {
            let fx = (column as f32 + 0.5) / COLUMNS as f32;
            let sx = rect[0] + fx * rect[2];
            let (px, py) = cover_source_pixel(
                frame.width,
                frame.height,
                surface_width,
                surface_height,
                mirrored,
                [sx, sy],
            )?;
            let index = ((py as usize * frame.width as usize) + px as usize) * 4;
            sum += srgb_luminance(
                frame.rgba[index],
                frame.rgba[index + 1],
                frame.rgba[index + 2],
            );
            count += 1;
        }
    }
    (count > 0).then_some(sum / count as f32)
}

/// Picks the floating-pill palette for a sampled video region: dark glass with
/// light ink over dark video, light glass with dark ink over bright video, or
/// the active app theme while loading/revealing/erroring. Intermediate mixes
/// interpolate the full palette (plate, sheen, border, label and keycaps).
fn camera_pill_palette(
    t: &Theme,
    panel_open: bool,
    mix: Option<f32>,
) -> crate::views::launcher::FloatingPillPalette {
    use crate::views::launcher::FloatingPillPalette;
    match mix {
        None => FloatingPillPalette::from_theme(t, panel_open),
        Some(mix) => {
            let dark = FloatingPillPalette::from_theme(&Theme::new(false, t.glass), panel_open);
            let light = FloatingPillPalette::from_theme(&Theme::new(true, t.glass), panel_open);
            dark.lerp(light, mix)
        }
    }
}

// ---------------------------------------------------------------------------
// Opening animation geometry
// ---------------------------------------------------------------------------

const RETRO_REVEAL_DURATION: Duration = Duration::from_millis(280);
const RETRO_EXPOSURE_DURATION: Duration = Duration::from_millis(220);
const OPENED_STATUS_DURATION: Duration = Duration::from_millis(3200);
const SPINNER_PERIOD_SECS: f32 = 0.9;
const IRIS_BLADE_COLOR: u32 = 0x232026;
const IRIS_SEAM_COLOR: u32 = 0x141118;
const CAMERA_BADGE_TOP: u32 = 0xff5b60;
const CAMERA_BADGE_BOTTOM: u32 = 0xdc2f3a;

/// Ease-in blade travel over ~280 ms: aperture fraction matches the reference
/// framing (t^1.5: ~0.20 at +100 ms, ~0.39 at +150 ms, ~0.62 at +200 ms).
pub(crate) fn retro_reveal_progress(elapsed_secs: f32) -> f32 {
    let duration = RETRO_REVEAL_DURATION.as_secs_f32();
    let t = (elapsed_secs / duration).clamp(0.0, 1.0);
    t.powf(1.5)
}

/// Smoothstep camera exposure fade-in (~220 ms) for the feed seen through the
/// Retro blades, matching the reference ramp from near-black to full video.
pub(crate) fn retro_exposure_progress(elapsed_secs: f32) -> f32 {
    let duration = RETRO_EXPOSURE_DURATION.as_secs_f32();
    let t = (elapsed_secs / duration).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Octagon apothem needed to cover the whole preview rectangle.
pub(crate) fn iris_max_apothem(width: f32, height: f32) -> f32 {
    let hw = width.max(0.0) * 0.5;
    let hh = height.max(0.0) * 0.5;
    ((hw + hh) / std::f32::consts::SQRT_2).max(hw).max(hh)
}

/// Sutherland-Hodgman clip of a polygon to the half-plane `normal·p >= offset`.
fn clip_polygon_half_plane(polygon: &[[f32; 2]], normal: [f32; 2], offset: f32) -> Vec<[f32; 2]> {
    if polygon.is_empty() {
        return Vec::new();
    }
    let eval = |p: [f32; 2]| normal[0] * p[0] + normal[1] * p[1] - offset;
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for index in 0..polygon.len() {
        let current = polygon[index];
        let next = polygon[(index + 1) % polygon.len()];
        let dc = eval(current);
        let dn = eval(next);
        let current_in = dc >= -1e-4;
        let next_in = dn >= -1e-4;
        if current_in {
            out.push(current);
        }
        if current_in != next_in {
            let denom = dc - dn;
            if denom.abs() > 1e-6 {
                let t = (dc / denom).clamp(0.0, 1.0);
                out.push([
                    current[0] + (next[0] - current[0]) * t,
                    current[1] + (next[1] - current[1]) * t,
                ]);
            }
        }
    }
    out
}

/// Ray from a seam origin along its blade direction to the viewport edge.
/// Returns `None` when the origin is already outside the viewport or the ray
/// has no positive length inside it (e.g. near the fully open state).
fn ray_rect_exit(
    origin: [f32; 2],
    direction: [f32; 2],
    width: f32,
    height: f32,
) -> Option<[f32; 2]> {
    const EPS: f32 = 1e-3;
    if !origin[0].is_finite()
        || !origin[1].is_finite()
        || origin[0] < -EPS
        || origin[0] > width + EPS
        || origin[1] < -EPS
        || origin[1] > height + EPS
    {
        return None;
    }
    let origin = [origin[0].clamp(0.0, width), origin[1].clamp(0.0, height)];
    let mut t = f32::INFINITY;
    if direction[0] > 1e-6 {
        t = t.min((width - origin[0]) / direction[0]);
    } else if direction[0] < -1e-6 {
        t = t.min((0.0 - origin[0]) / direction[0]);
    }
    if direction[1] > 1e-6 {
        t = t.min((height - origin[1]) / direction[1]);
    } else if direction[1] < -1e-6 {
        t = t.min((0.0 - origin[1]) / direction[1]);
    }
    if !t.is_finite() || t <= 0.5 {
        return None;
    }
    Some([
        (origin[0] + direction[0] * t).clamp(0.0, width),
        (origin[1] + direction[1] * t).clamp(0.0, height),
    ])
}

/// One moving shutter blade seam: starts at the octagon corner
/// `center + d * (tan(pi/8) * n + t)` and runs outward parallel to `n`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct IrisSeam {
    pub(crate) origin: [f32; 2],
    pub(crate) end: [f32; 2],
    pub(crate) normal: [f32; 2],
}

/// Blade seams for a regular octagonal aperture of the given apothem. At
/// `apothem == 0` all eight seams meet at the center (the closed rest state);
/// as the aperture opens each seam slides tangentially with its corner and is
/// clipped at the viewport edge (or skipped once its origin leaves view).
pub(crate) fn iris_seams(width: f32, height: f32, apothem: f32) -> Vec<IrisSeam> {
    let mut seams = Vec::with_capacity(8);
    if width <= 0.0 || height <= 0.0 || !apothem.is_finite() {
        return seams;
    }
    let max = iris_max_apothem(width, height);
    let d = apothem.clamp(0.0, max);
    if d >= max - 0.05 {
        return seams;
    }
    let center = [width * 0.5, height * 0.5];
    let blade_tan = std::f32::consts::FRAC_PI_8.tan();
    for index in 0..8 {
        let angle = index as f32 * std::f32::consts::FRAC_PI_4;
        let normal = [angle.cos(), angle.sin()];
        let tangent = [-normal[1], normal[0]];
        let origin = [
            center[0] + d * (blade_tan * normal[0] + tangent[0]),
            center[1] + d * (blade_tan * normal[1] + tangent[1]),
        ];
        if let Some(end) = ray_rect_exit(origin, normal, width, height) {
            seams.push(IrisSeam {
                origin,
                end,
                normal,
            });
        }
    }
    seams
}

/// Custom-painted camera shutter: eight dark blades outside a regular
/// octagonal aperture whose apothem is `apothem`, with dark seams attached to
/// the moving aperture corners and sliding tangentially along with the blades.
pub(crate) fn iris_shape(width: f32, height: f32, apothem: f32) -> Shape {
    let mut shape = Shape::new();
    if width <= 0.0 || height <= 0.0 || !apothem.is_finite() {
        return shape;
    }
    let max = iris_max_apothem(width, height);
    let d = apothem.clamp(0.0, max);
    if d >= max - 0.05 {
        return shape;
    }
    let center = [width * 0.5, height * 0.5];
    let rect = [[0.0, 0.0], [width, 0.0], [width, height], [0.0, height]];
    let blade = rgb(IRIS_BLADE_COLOR);
    let seam = rgb(IRIS_SEAM_COLOR);
    for index in 0..8 {
        let angle = index as f32 * std::f32::consts::FRAC_PI_4;
        let normal = [angle.cos(), angle.sin()];
        let offset = normal[0] * center[0] + normal[1] * center[1] + d;
        let region = clip_polygon_half_plane(&rect, normal, offset);
        if region.len() >= 3 {
            shape = shape.fill(region, blade);
        }
    }
    for ray in iris_seams(width, height, d) {
        let distance =
            ((ray.end[0] - ray.origin[0]).powi(2) + (ray.end[1] - ray.origin[1]).powi(2)).sqrt();
        if distance > 0.5 {
            shape = shape.segment(ray.origin, ray.end, 2.5, LineCap::Butt, seam);
        }
    }
    shape
}

fn spinner_arc_shape(size: f32, phase: f32, color: Color) -> Shape {
    let center = [size * 0.5, size * 0.5];
    let radius = (size * 0.5 - size * 0.11).max(1.5);
    let start = phase * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
    let sweep = std::f32::consts::TAU * 0.72;
    let steps = 20usize;
    let points: Vec<[f32; 2]> = (0..=steps)
        .map(|index| {
            let angle = start + sweep * index as f32 / steps as f32;
            [
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]
        })
        .collect();
    Shape::new().stroke_with(points, false, (size * 0.13).max(1.4), LineCap::Round, color)
}

fn spinner_radial_shape(size: f32, phase: f32, color: Color) -> Shape {
    let center = [size * 0.5, size * 0.5];
    let inner = size * 0.15;
    let outer = size * 0.47;
    let width = (size * 0.14).max(1.5);
    let spin = phase * std::f32::consts::TAU;
    let mut shape = Shape::new();
    for index in 0..8 {
        let angle = index as f32 * std::f32::consts::TAU / 8.0 + spin;
        let normal = [angle.cos(), angle.sin()];
        let lag = (index as f32 - phase * 8.0).rem_euclid(8.0) / 8.0;
        let alpha = 0.16 + 0.84 * (1.0 - lag).powf(1.35);
        let start = [center[0] + normal[0] * inner, center[1] + normal[1] * inner];
        let end = [center[0] + normal[0] * outer, center[1] + normal[1] * outer];
        shape = shape.segment(start, end, width, LineCap::Round, color.alpha(alpha));
    }
    shape
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

fn sans(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn mono(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).mono()
}

/// Raycast-style red rounded-square Open Camera badge with an aperture mark.
/// Shared by search rows, preview, footer bar and command configuration.
pub(crate) fn camera_badge(size: f32, scale: f32) -> El {
    let top = rgb(CAMERA_BADGE_TOP);
    let bottom = rgb(CAMERA_BADGE_BOTTOM);
    el().size(size, size)
        .center()
        .radius((size * 0.27).clamp(5.0, 11.0))
        .continuous_corners()
        .fill(bottom)
        .gradient(top, bottom)
        .border(1.0, Color::WHITE.alpha(0.18))
        .child(centered_icon(
            Icon::Aperture,
            size,
            size * 0.62,
            Color::WHITE,
            scale,
        ))
}

fn keycap(label: &str, palette: crate::views::launcher::FloatingPillPalette) -> El {
    row()
        .h(20.0)
        .min_w(20.0)
        .px(5.0)
        .center()
        .radius(6.0)
        .fill(palette.keycap_fill)
        .border(1.0, palette.keycap_border)
        .child(
            text(label)
                .font(mono(10.0, 500.0))
                .color(palette.keycap_text),
        )
}

fn spinner_arc_el(size: f32, phase: f32, color: Color) -> El {
    el().key("camera-spinner-arc")
        .size(size, size)
        .shape(spinner_arc_shape(size, phase, color))
}

fn spinner_radial_el(size: f32, phase: f32, color: Color) -> El {
    el().key("camera-spinner")
        .size(size, size)
        .shape(spinner_radial_shape(size, phase, color))
}

fn camera_status_pill(s: &Launcher, mode: &CameraUi, t: &Theme, scale: f32) -> El {
    let panel_open = s.panel.is_some();
    let opened = mode.show_opened_status();
    let retro_loading = mode.show_retro_loading();
    let label = if opened {
        "Opened camera"
    } else if retro_loading {
        "Opening camera"
    } else {
        "Open Camera"
    };
    let palette = camera_pill_palette(t, panel_open, mode.status_foreground());
    let mut pill = crate::views::launcher::floating_pill_with_palette(
        "camera-status",
        label.to_owned(),
        palette,
    )
    .role("group")
    .pin(
        Some(FLOATING_FOOTER_INSET),
        None,
        None,
        Some(FLOATING_FOOTER_INSET),
    );
    if opened {
        let dot = rgb(0x3ddc6a);
        pill = pill
            .child(
                el().size(6.0, 6.0)
                    .radius(3.0)
                    .fill(dot)
                    .box_shadow(rune::Shadow {
                        x: 0.0,
                        y: 0.0,
                        blur: 6.0,
                        spread: 0.0,
                        color: dot.alpha(0.65),
                        inset: false,
                    }),
            )
            .child(
                text(label)
                    .font(sans(12.0, 500.0).lh(18.0))
                    .color(palette.text),
            );
    } else if retro_loading {
        pill = pill
            .child(spinner_arc_el(
                14.0,
                mode.spinner_phase(),
                palette.text.alpha(0.9),
            ))
            .child(
                text(label)
                    .font(sans(12.0, 500.0).lh(18.0))
                    .color(palette.text.alpha(0.9)),
            );
    } else {
        pill = pill.child(camera_badge(18.0, scale)).child(
            text(label)
                .font(sans(12.0, 500.0).lh(18.0))
                .color(palette.text),
        );
    }
    pill
}

fn camera_take_photo_pill(s: &Launcher, mode: &CameraUi, t: &Theme) -> El {
    let panel_open = s.panel.is_some();
    let can_take = mode.pixels.is_some() && !mode.photo_pending && !mode.photo_dialog_open;
    let palette = camera_pill_palette(t, panel_open, mode.take_photo_foreground());
    let mut pill = crate::views::launcher::floating_pill_with_palette(
        "camera-take-photo",
        "Take Photo".to_owned(),
        palette,
    );
    if can_take {
        pill = pill
            .role("button")
            .focusable(true)
            .hit()
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut Launcher, tx: &mut Tx| s.camera_take_photo(tx));
    } else {
        pill = pill.role("button").opacity(0.55);
    }
    pill.child(
        text("Take Photo")
            .font(sans(12.0, 500.0).lh(18.0))
            .color(if can_take {
                palette.text
            } else {
                palette.muted_text
            }),
    )
    .child(keycap(platform_ui::enter_key(), palette))
}

fn camera_back_button(t: &Theme, scale: f32) -> El {
    let fill = if t.dark {
        if t.glass {
            rgb(0x3c3c3e).alpha(0.52)
        } else {
            rgb(0x37373a)
        }
    } else if t.glass {
        rgb(0x3c3c3e).alpha(0.42)
    } else {
        rgb(0x454548)
    };
    row()
        .key("camera-back")
        .role("button")
        .label("Back")
        .help("Back")
        .focusable(true)
        .hit()
        .pin(Some(18.0), Some(18.0), None, None)
        .size(27.0, 27.0)
        .center()
        .radius(8.0)
        .fill(fill)
        .backdrop_blur(t.glass_blur(16.0))
        .border(1.0, Color::WHITE.alpha(0.16))
        .hover(rgb(0x55555a).alpha(0.68))
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut Launcher, tx: &mut Tx| s.close_camera(tx))
        .child(centered_icon(Icon::Back, 27.0, 13.0, Color::WHITE, scale))
}

fn minimal_loading_overlay(mode: &CameraUi) -> El {
    col()
        .key("camera-opening")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .gap(10.0)
        .child(spinner_radial_el(
            18.0,
            mode.spinner_phase(),
            Color::WHITE.alpha(0.92),
        ))
        .child(
            text("Opening Camera…")
                .font(sans(14.0, 450.0))
                .color(Color::WHITE.alpha(0.72)),
        )
}

fn camera_error_overlay(
    title: &str,
    message: &str,
    over_frame: bool,
    hint: Option<String>,
    scale: f32,
) -> El {
    let mut layer = el()
        .key("camera-error")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    if over_frame {
        layer = layer.fill(Color::BLACK.alpha(0.56)).backdrop_blur(18.0);
    }
    let mut body = col()
        .key("camera-error-body")
        .w_full()
        .h_full()
        .center()
        .gap(10.0)
        .padding(32.0)
        .child(
            el().size(46.0, 46.0)
                .center()
                .radius(14.0)
                .fill(rgb(0xff6b6b).alpha(0.16))
                .border(1.0, rgb(0xff6b6b).alpha(0.30))
                .child(centered_icon(
                    Icon::Warning,
                    46.0,
                    22.0,
                    rgb(0xff8a8a),
                    scale,
                )),
        )
        .child(
            text(title.to_owned())
                .font(sans(17.0, 600.0))
                .color(Color::WHITE)
                .align(rune::Align::Center),
        )
        .child(
            text(message.to_owned())
                .font(sans(12.5, 450.0).lh(18.0))
                .color(Color::WHITE.alpha(0.72))
                .wrap()
                .align(rune::Align::Center)
                .max_w(440.0),
        );
    if let Some(hint) = hint {
        body = body.child(
            text(hint)
                .font(sans(11.5, 500.0))
                .color(Color::WHITE.alpha(0.5))
                .align(rune::Align::Center),
        );
    }
    layer.child(body)
}

/// Full-panel Open Camera surface: edge-to-edge preview with no reserved
/// footer, custom iris/spinner opening layers, error state, floating launcher
/// pills (status, Take Photo, Actions) and floating back button.
pub(crate) fn camera_surface(s: &Launcher, mode: &CameraUi, t: &Theme, scale: f32) -> El {
    let stage_fill = match mode.animation {
        CameraOpenAnimation::Retro => rgb(IRIS_BLADE_COLOR),
        CameraOpenAnimation::Minimal => rgb(0x1c1b1f),
    };
    let mut surface = el()
        .key("camera-surface")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(stage_fill);
    if mode.animation == CameraOpenAnimation::Minimal && mode.pixels.is_none() {
        surface = surface.radial_gradient(
            [0.46, 0.36],
            520.0,
            [
                (0.0, rgb(0x272728)),
                (0.52, rgb(0x202021)),
                (1.0, rgb(0x181819)),
            ],
        );
    }
    if let Some(pixels) = mode.pixels.as_ref() {
        surface = surface.child(
            el().key("camera-frame")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fill)),
        );
    }
    if let Some(dim) = mode.retro_exposure_overlay() {
        surface = surface.child(
            el().key("camera-exposure")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .fill(Color::BLACK.alpha(dim)),
        );
    }
    if let Some(apothem) = mode.iris_apothem() {
        let shape = iris_shape(theme::WIDTH, CAMERA_HEIGHT, apothem);
        surface = surface.child(
            el().key("camera-iris")
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .shape(shape),
        );
    }
    if mode.animation == CameraOpenAnimation::Minimal && mode.spinner_active() {
        surface = surface.child(minimal_loading_overlay(mode));
    }
    if let Some(error) = mode.error.as_deref() {
        let hint = mode.can_retry().then(|| {
            format!(
                "Open Actions ({}) and choose Try Again.",
                platform_ui::shortcut_label("Ctrl K")
            )
        });
        surface = surface.child(camera_error_overlay(
            camera_error_title(error),
            error,
            mode.pixels.is_some(),
            hint,
            scale,
        ));
    } else if !mode.loading && mode.devices.is_empty() && mode.pixels.is_none() {
        let hint = mode.can_retry().then(|| {
            format!(
                "Open Actions ({}) and choose Try Again.",
                platform_ui::shortcut_label("Ctrl K")
            )
        });
        surface = surface.child(camera_error_overlay(
            "No camera found",
            "Connect a camera, then reopen Open Camera.",
            false,
            hint,
            scale,
        ));
    }
    let actions_open = s.panel.is_some() || (s.ai.quick.open && s.ai.quick.menu.is_some());
    let actions_palette = camera_pill_palette(t, actions_open, mode.actions_foreground());
    let right_pills = row()
        .key("camera-footer-actions")
        .pin(
            None,
            None,
            Some(FLOATING_FOOTER_INSET),
            Some(FLOATING_FOOTER_INSET),
        )
        .gap(8.0)
        .items_center()
        .child(camera_take_photo_pill(s, mode, t))
        .child(crate::views::launcher::floating_actions_button_with_palette(actions_palette));
    surface = surface
        .child(camera_status_pill(s, mode, t, scale))
        .child(right_pills)
        .child(camera_back_button(t, scale));
    surface
}

/// Feedback block shown inside the camera Actions popup for saved-photo
/// controls and save/open errors (moved from the old camera sidebar).
pub(crate) fn camera_actions_status(mode: &CameraUi, t: &Theme) -> Option<El> {
    let block = col()
        .key("camera-actions-status")
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(3.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border);
    if let Some(notice) = mode.notice.as_ref() {
        return Some(
            block
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .items_center()
                        .child(icon(Icon::Warning.rune(), 14.0).color(t.danger))
                        .child(
                            text("Camera notice")
                                .font(sans(12.0, 600.0))
                                .color(t.danger),
                        ),
                )
                .child(
                    text(notice.clone())
                        .font(sans(11.5, 450.0).lh(16.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        );
    }
    if mode.photo_pending {
        let file = mode
            .pending_path
            .as_deref()
            .map(display_file_name)
            .unwrap_or_else(|| "photo.png".to_owned());
        return Some(
            block
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .items_center()
                        .child(icon(Icon::Camera.rune(), 14.0).color(t.muted_text))
                        .child(text("Saving photo…").font(sans(12.0, 600.0)).color(t.text)),
                )
                .child(
                    text(file)
                        .font(mono(10.5, 450.0))
                        .color(t.muted_text)
                        .truncate(),
                ),
        );
    }
    match mode.photo_feedback.as_ref()? {
        PhotoFeedback::Saved(path) => {
            let full_path = path.display().to_string();
            Some(
                block
                    .child(
                        row()
                            .w_full()
                            .gap(7.0)
                            .items_center()
                            .child(icon(Icon::Check.rune(), 14.0).color(t.text))
                            .child(
                                text("Photo saved")
                                    .font(sans(12.0, 600.0))
                                    .color(t.text)
                                    .grow(1.0),
                            ),
                    )
                    .child(
                        text(display_file_name(path))
                            .font(mono(10.5, 450.0))
                            .color(t.muted_text)
                            .truncate()
                            .help(full_path),
                    ),
            )
        }
        PhotoFeedback::Failed(error) => Some(
            block
                .child(
                    row()
                        .w_full()
                        .gap(7.0)
                        .items_center()
                        .child(icon(Icon::Warning.rune(), 14.0).color(t.danger))
                        .child(
                            text("Photo not saved")
                                .font(sans(12.0, 600.0))
                                .color(t.text),
                        ),
                )
                .child(
                    text(error.clone())
                        .font(sans(11.5, 450.0).lh(16.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        ),
    }
}

/// Open Camera command detail control for the Extensions settings tab:
/// "Open Animation" label, combobox and searchable Minimal/Retro dropdown.
pub(crate) fn camera_open_animation_control(s: &Launcher, t: &Theme, scale: f32) -> El {
    let current = s.home.preferences.camera_open_animation;
    let state = &s.settings.camera_animation;
    let combo_open = state.animation_open;
    let combo = row()
        .key("camera-animation-combo")
        .role("button")
        .label(format!("Open Animation: {}", animation_label(current)))
        .focusable(true)
        .hit()
        .w_full()
        .h(42.0)
        .px(14.0)
        .gap(8.0)
        .items_center()
        .radius(CONTROL_RADIUS)
        .fill(if combo_open {
            t.selected(s.glass)
        } else {
            t.field
        })
        .border(1.0, t.border)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut Launcher, tx: &mut Tx| s.toggle_camera_animation_menu(tx))
        .child(
            text(animation_label(current))
                .font(sans(15.0, 500.0))
                .color(t.text)
                .grow(1.0),
        )
        .child(centered_icon(
            if combo_open {
                Icon::ChevronUp
            } else {
                Icon::ChevronDown
            },
            42.0,
            14.0,
            t.muted_text,
            scale,
        ));
    let mut section = col()
        .key("camera-open-animation")
        .w_full()
        .gap(0.0)
        .child(
            text("Open Animation")
                .font(sans(12.5, 500.0))
                .color(t.muted_text),
        )
        .child(el().h(10.0))
        .child(combo);
    if combo_open {
        let filtered = state.filtered();
        let selected = if filtered.is_empty() {
            0
        } else {
            state.animation_selected.min(filtered.len() - 1)
        };
        let search = text_input(&state.animation_search, sans(14.5, 450.0).lh(20.0))
            .key("camera-animation-search")
            .label("Search animations")
            .single_line()
            .grow(1.0)
            .h(36.0)
            .py(5.0)
            .color(t.text)
            .placeholder("Search...", t.muted_text)
            .on_edit(|s: &mut Launcher| &mut s.settings.camera_animation.animation_search)
            .on_input_change(|s: &mut Launcher, _tx: &mut Tx| {
                s.settings.camera_animation.animation_selected = 0;
            });
        let mut rows = col().w_full().padding(6.0).gap(2.0);
        if filtered.is_empty() {
            rows = rows.child(
                row().w_full().h(46.0).px(12.0).items_center().child(
                    text("No animations found")
                        .font(sans(13.5, 450.0))
                        .color(t.muted_text),
                ),
            );
        } else {
            for (index, option) in filtered.iter().copied().enumerate() {
                let highlighted = index == selected;
                let mut item = row()
                    .key(format!("camera-animation-{}", animation_id(option)))
                    .role("button")
                    .label(animation_label(option).to_owned())
                    .focusable(true)
                    .hit()
                    .w_full()
                    .h(40.0)
                    .px(12.0)
                    .gap(8.0)
                    .items_center()
                    .radius(8.0)
                    .fill(if highlighted {
                        t.selected(s.glass)
                    } else {
                        CLEAR
                    })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                        s.set_camera_open_animation(option);
                        tx.focus("camera-animation-combo", false);
                    })
                    .child(
                        text(animation_label(option))
                            .font(sans(14.5, 500.0))
                            .color(t.text)
                            .grow(1.0),
                    );
                if option == CameraOpenAnimation::Retro {
                    item = item.child(text("Default").font(sans(12.5, 450.0)).color(t.muted_text));
                }
                rows = rows.child(item);
            }
        }
        let menu_card = col()
            .key("camera-animation-menu-card")
            .w_full()
            .radius(12.0)
            .continuous_corners()
            .fill(t.modal_fill())
            .backdrop_blur(t.glass_blur(18.0))
            .border(1.0, t.border_strong)
            .box_shadow(rune::Shadow {
                x: 0.0,
                y: 10.0,
                blur: 28.0,
                spread: -4.0,
                color: Color::BLACK.alpha(0.34),
                inset: false,
            })
            .on_press(|_: &mut Launcher, _: &mut Tx| {})
            .child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(4.0)
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
                    .border_layout()
                    .child(search),
            )
            .child(rows);
        section = section.child(
            col()
                .key("camera-animation-menu")
                .w_full()
                .pt(6.0)
                .child(menu_card),
        );
    }
    section
}

/// Synthetic warm desk/wall frame used when `ANSA_CAMERA_FIXTURE` is set in a
/// debug build, so the camera UI can be inspected without webcam hardware.
fn synthetic_frame() -> CameraFrame {
    const W: u32 = 640;
    const H: u32 = 400;
    let mut rgba = vec![0u8; (W * H * 4) as usize];
    let aspect = W as f32 / H as f32;
    for y in 0..H {
        let fy = y as f32 / H as f32;
        for x in 0..W {
            let fx = x as f32 / W as f32;
            let mut r = 156.0 + 58.0 * (1.0 - fx) + 18.0 * (1.0 - fy);
            let mut g = 140.0 + 44.0 * (1.0 - fx) + 12.0 * (1.0 - fy);
            let mut b = 124.0 + 42.0 * (1.0 - fx);
            let glow_dx = (fx - 0.78) * aspect;
            let glow_dy = fy - 0.34;
            let glow = (-(glow_dx * glow_dx + glow_dy * glow_dy) * 9.0).exp();
            r += 85.0 * glow;
            g += 58.0 * glow;
            b += 12.0 * glow;
            if fy > 0.30
                && fy < 0.78
                && ((fx > 0.03 && fx < 0.30) || (fx > 0.72 && fx < 0.98))
                && ((fy > 0.40 && fy < 0.435)
                    || (fy > 0.56 && fy < 0.595)
                    || (fy > 0.72 && fy < 0.755))
            {
                r *= 0.25;
                g *= 0.22;
                b *= 0.20;
            }
            let plant_dx = fx - 0.20;
            let plant_dy = fy - 0.66;
            if plant_dx * plant_dx * 4.0 + plant_dy * plant_dy < 0.008 {
                r = 40.0;
                g = 92.0;
                b = 48.0;
            }
            if fy > 0.80 {
                let desk = (fy - 0.80) / 0.20;
                r = 128.0 + 60.0 * (1.0 - desk);
                g = 98.0 + 40.0 * (1.0 - desk);
                b = 72.0 + 30.0 * (1.0 - desk);
            }
            let body = (fx - 0.48).powi(2) / 0.038 + (fy - 0.88).powi(2) / 0.16 < 1.0;
            if body && fy > 0.48 {
                r = 28.0;
                g = 27.0;
                b = 30.0;
            }
            let head = (fx - 0.48).powi(2) * 11.0 + (fy - 0.42).powi(2) * 13.0 < 0.034;
            if head && fy > 0.24 {
                r = 196.0;
                g = 152.0;
                b = 126.0;
            }
            let hair = (fx - 0.48).powi(2) * 11.0 + (fy - 0.34).powi(2) * 16.0 < 0.020;
            if hair {
                r = 24.0;
                g = 21.0;
                b = 20.0;
            }
            let laptop_x = (fx - 0.80) / 0.22;
            let laptop_y = (fy - 0.86) / 0.22;
            if laptop_x.abs() <= 1.0 && laptop_y.abs() <= 1.0 && fx > 0.62 && fy > 0.66 {
                r = 150.0;
                g = 150.0;
                b = 154.0;
            }
            let idx = ((y * W + x) * 4) as usize;
            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }
    CameraFrame {
        width: W,
        height: H,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid_frame(width: u32, height: u32, color: [u8; 3]) -> CameraFrame {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            rgba.extend_from_slice(&[color[0], color[1], color[2], 255]);
        }
        CameraFrame {
            width,
            height,
            rgba,
        }
    }

    fn split_frame(
        width: u32,
        height: u32,
        split_x: u32,
        left: [u8; 3],
        right: [u8; 3],
    ) -> CameraFrame {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _y in 0..height {
            for x in 0..width {
                let color = if x < split_x { left } else { right };
                rgba.extend_from_slice(&[color[0], color[1], color[2], 255]);
            }
        }
        CameraFrame {
            width,
            height,
            rgba,
        }
    }

    fn fixture_mode_with_frame(
        animation: CameraOpenAnimation,
        frame: Arc<CameraFrame>,
    ) -> CameraUi {
        let mut mode = CameraUi::test_fixture(animation, Duration::ZERO, None);
        mode.mirror = false;
        mode.pixels_mirror = false;
        if let Some(fixture) = mode.fixture.as_mut() {
            fixture.frame = frame;
        }
        mode
    }

    #[test]
    fn mirror_flips_rgba_pixels_without_touching_rows() {
        // 2x2 image: top row red, green; bottom row blue, white.
        let rgba = [
            255, 0, 0, 255, 0, 255, 0, 255, // top row
            0, 0, 255, 128, 255, 255, 255, 255, // bottom row
        ];
        let flipped = flip_rgba_horizontal(2, 2, &rgba).expect("valid frame");
        assert_eq!(
            flipped,
            vec![
                0, 255, 0, 255, 255, 0, 0, 255, // top row reversed
                255, 255, 255, 255, 0, 0, 255, 128, // bottom row reversed
            ]
        );
        assert!(flip_rgba_horizontal(2, 2, &rgba[..12]).is_none());
        assert!(flip_rgba_horizontal(0, 2, &[]).is_none());
    }

    #[test]
    fn frame_pixels_rejects_malformed_frames() {
        let bad = CameraFrame {
            width: 3,
            height: 2,
            rgba: vec![0; 12],
        };
        assert!(frame_pixels(&bad, false).is_none());
        let good = CameraFrame {
            width: 1,
            height: 1,
            rgba: vec![10, 20, 30, 255],
        };
        assert!(frame_pixels(&good, false).is_some());
        assert!(frame_pixels(&good, true).is_some());
    }

    #[test]
    fn photo_names_are_timestamped_pngs_and_never_overwrite() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = unique_photo_path(dir.path(), 0);
        assert_eq!(
            first.file_name().and_then(|name| name.to_str()),
            Some("ansa-camera-1970-01-01-00-00-00.png")
        );
        std::fs::write(&first, b"existing").expect("fixture file");
        let second = unique_photo_path(dir.path(), 0);
        assert_eq!(
            second.file_name().and_then(|name| name.to_str()),
            Some("ansa-camera-1970-01-01-00-00-00-2.png")
        );
        assert_ne!(first, second);
        assert_eq!(std::fs::read(&first).expect("original kept"), b"existing");
        std::fs::write(&second, b"existing 2").expect("second fixture file");
        let third = unique_photo_path(dir.path(), 0);
        assert_eq!(
            third.file_name().and_then(|name| name.to_str()),
            Some("ansa-camera-1970-01-01-00-00-00-3.png")
        );
    }

    #[test]
    fn photo_paths_keep_or_gain_a_png_extension() {
        assert_eq!(
            normalize_photo_path(PathBuf::from(r"C:\Pictures\shot")),
            PathBuf::from(r"C:\Pictures\shot.png")
        );
        assert_eq!(
            normalize_photo_path(PathBuf::from(r"C:\Pictures\shot.jpeg")),
            PathBuf::from(r"C:\Pictures\shot.png")
        );
        assert_eq!(
            normalize_photo_path(PathBuf::from(r"C:\Pictures\shot.PNG")),
            PathBuf::from(r"C:\Pictures\shot.PNG")
        );
    }

    #[test]
    fn camera_errors_have_specific_titles_and_retry_rules() {
        assert_eq!(
            camera_error_title("No cameras found. Connect a camera and reopen Open Camera."),
            "No camera found"
        );
        assert_eq!(
            camera_error_title(
                "Camera access was denied. Allow desktop apps to access your camera."
            ),
            "Camera access denied"
        );
        assert_eq!(
            camera_error_title("The camera stopped sending video. Select it again to retry."),
            "Camera preview stopped"
        );
        assert_eq!(
            camera_error_title("Open Camera is currently available on Windows."),
            "Camera unavailable"
        );
        assert!(camera_supports_retry("No cameras found."));
        assert!(!camera_supports_retry(
            "Open Camera is currently available on Windows."
        ));
    }

    #[test]
    fn typing_camera_does_not_implicitly_open_the_camera() {
        assert!(crate::features::feature_prefix("camera").is_none());
        assert!(crate::features::feature_prefix("camera ").is_none());
    }

    #[test]
    fn pill_ink_hysteresis_has_a_deadband() {
        let middle = (PILL_DARK_INK_ABOVE + PILL_LIGHT_INK_BELOW) * 0.5;
        let mut ink = PillInk::Light;
        ink = next_pill_ink(ink, middle);
        assert_eq!(ink, PillInk::Light, "deadband holds light ink");
        ink = next_pill_ink(ink, PILL_DARK_INK_ABOVE - 0.01);
        assert_eq!(ink, PillInk::Light);
        ink = next_pill_ink(ink, PILL_DARK_INK_ABOVE);
        assert_eq!(ink, PillInk::Dark);
        ink = next_pill_ink(ink, middle);
        assert_eq!(ink, PillInk::Dark, "deadband holds dark ink");
        ink = next_pill_ink(ink, PILL_LIGHT_INK_BELOW + 0.01);
        assert_eq!(ink, PillInk::Dark);
        ink = next_pill_ink(ink, PILL_LIGHT_INK_BELOW);
        assert_eq!(ink, PillInk::Light);
        assert_eq!(next_pill_ink(PillInk::Dark, f32::NAN), PillInk::Dark);
    }

    #[test]
    fn cover_sampling_accounts_for_crop_and_mirror() {
        // Wide 2x frame on a 860x544 surface: cover-fit crops the center
        // 860 columns horizontally (source x 430..1290).
        assert_eq!(
            cover_source_pixel(1720, 544, 860.0, 544.0, false, [0.0, 0.0]),
            Some((430, 0))
        );
        assert_eq!(
            cover_source_pixel(1720, 544, 860.0, 544.0, false, [859.0, 543.0]),
            Some((1289, 543))
        );
        assert_eq!(
            cover_source_pixel(1720, 544, 860.0, 544.0, true, [0.0, 0.0]),
            Some((1289, 0))
        );
        assert_eq!(
            cover_source_pixel(1720, 544, 860.0, 544.0, true, [859.0, 543.0]),
            Some((430, 543))
        );
        // Tall 860x1088 frame on the same surface crops vertically instead.
        assert_eq!(
            cover_source_pixel(860, 1088, 860.0, 544.0, false, [0.0, 0.0]),
            Some((0, 272))
        );
        assert_eq!(
            cover_source_pixel(860, 1088, 860.0, 544.0, false, [859.0, 543.0]),
            Some((859, 815))
        );
        // Narrow 430x544 frame covers by scaling 2x and crops vertically.
        assert_eq!(
            cover_source_pixel(430, 544, 860.0, 544.0, false, [0.0, 0.0]),
            Some((0, 136))
        );
        assert_eq!(
            cover_source_pixel(430, 544, 860.0, 544.0, false, [859.0, 543.0]),
            Some((429, 408))
        );

        let rects = camera_pill_sample_rects(status_pill_estimate_width(true, false));
        // Only the visible center of a wide frame is dark; the bright cropped
        // sides must not influence the under-pill luminance.
        let mut wide = solid_frame(1720, 544, [242, 236, 226]);
        for y in 0..544 {
            for x in 430..1290 {
                let index = ((y * 1720 + x) * 4) as usize;
                wide.rgba[index..index + 4].copy_from_slice(&[16, 17, 20, 255]);
            }
        }
        for rect in [rects.status, rects.take_photo, rects.actions] {
            let luma = sample_region_luminance(&wide, false, theme::WIDTH, CAMERA_HEIGHT, rect)
                .expect("cropped sample");
            assert!(luma < PILL_LIGHT_INK_BELOW, "cropped sample was {luma}");
        }
    }

    #[test]
    fn bright_dark_and_mixed_fixtures_drive_independent_pill_inks() {
        let (w, h) = (theme::WIDTH as u32, CAMERA_HEIGHT as u32);
        let bright_color = [242, 236, 226];
        let dark_color = [16, 17, 20];
        let bright = Arc::new(solid_frame(w, h, bright_color));
        let dark = Arc::new(solid_frame(w, h, dark_color));
        let mixed = Arc::new(split_frame(w, h, w / 2, dark_color, bright_color));

        let rects = camera_pill_sample_rects(status_pill_estimate_width(true, false));
        let luma = |frame: &CameraFrame, mirrored: bool, rect: [f32; 4]| {
            sample_region_luminance(frame, mirrored, theme::WIDTH, CAMERA_HEIGHT, rect)
                .expect("fixture luminance")
        };
        assert!(luma(&bright, false, rects.status) >= PILL_DARK_INK_ABOVE);
        assert!(luma(&bright, false, rects.take_photo) >= PILL_DARK_INK_ABOVE);
        assert!(luma(&bright, false, rects.actions) >= PILL_DARK_INK_ABOVE);
        assert!(luma(&dark, false, rects.status) <= PILL_LIGHT_INK_BELOW);
        assert!(luma(&dark, false, rects.take_photo) <= PILL_LIGHT_INK_BELOW);
        assert!(luma(&dark, false, rects.actions) <= PILL_LIGHT_INK_BELOW);
        // Mixed fixture: left status pill over dark, adjacent right pills over bright.
        assert!(luma(&mixed, false, rects.status) <= PILL_LIGHT_INK_BELOW);
        assert!(luma(&mixed, false, rects.take_photo) >= PILL_DARK_INK_ABOVE);
        assert!(luma(&mixed, false, rects.actions) >= PILL_DARK_INK_ABOVE);
        // Mirroring swaps which side of the source frame sits under each pill.
        assert!(luma(&mixed, true, rects.status) >= PILL_DARK_INK_ABOVE);
        assert!(luma(&mixed, true, rects.take_photo) <= PILL_LIGHT_INK_BELOW);
        assert!(luma(&mixed, true, rects.actions) <= PILL_LIGHT_INK_BELOW);

        // Bright fixture: every pill chooses dark ink (and the light glass palette).
        let mut bright_mode = fixture_mode_with_frame(CameraOpenAnimation::Minimal, bright.clone());
        let (_, _) = bright_mode.poll();
        assert!(bright_mode.adaptive_ink_active());
        assert_eq!(bright_mode.status_ink, PillInk::Dark);
        assert_eq!(bright_mode.take_photo_ink, PillInk::Dark);
        assert_eq!(bright_mode.actions_ink, PillInk::Dark);

        // Dark fixture: every pill stays on light ink (dark glass palette).
        let mut dark_mode = fixture_mode_with_frame(CameraOpenAnimation::Minimal, dark.clone());
        let (_, _) = dark_mode.poll();
        assert_eq!(dark_mode.status_ink, PillInk::Light);
        assert_eq!(dark_mode.take_photo_ink, PillInk::Light);
        assert_eq!(dark_mode.actions_ink, PillInk::Light);

        // Mixed fixture: left status pill and right pills resolve independently.
        let mut mixed_mode = fixture_mode_with_frame(CameraOpenAnimation::Minimal, mixed);
        let (changed, _) = mixed_mode.poll();
        assert!(changed);
        assert_eq!(mixed_mode.status_ink, PillInk::Light);
        assert_eq!(mixed_mode.take_photo_ink, PillInk::Dark);
        assert_eq!(mixed_mode.actions_ink, PillInk::Dark);
        // Mirroring flips the sampled sides and refreshes the inks immediately.
        mixed_mode.toggle_mirror();
        assert_eq!(mixed_mode.status_ink, PillInk::Dark);
        assert_eq!(mixed_mode.take_photo_ink, PillInk::Light);
        assert_eq!(mixed_mode.actions_ink, PillInk::Light);
    }

    #[test]
    fn camera_pills_keep_theme_fallback_during_loading_iris_and_error() {
        let (w, h) = (theme::WIDTH as u32, CAMERA_HEIGHT as u32);
        let bright = Arc::new(solid_frame(w, h, [242, 236, 226]));

        // Retro loading/iris reveal keeps the theme palette until the iris opens.
        let mut retro = fixture_mode_with_frame(CameraOpenAnimation::Retro, bright.clone());
        assert_eq!(retro.status_foreground(), None);
        let (_, _) = retro.poll();
        assert!(!retro.revealed);
        assert_eq!(retro.status_foreground(), None);
        assert_eq!(retro.take_photo_foreground(), None);
        assert_eq!(retro.actions_foreground(), None);
        assert!(!retro.status_mix.animating());
        retro.reveal_started = Some(Instant::now() - Duration::from_millis(400));
        let (_, _) = retro.poll();
        assert!(retro.revealed);
        assert_eq!(retro.status_foreground(), Some(1.0));
        assert_eq!(retro.take_photo_foreground(), Some(1.0));
        assert_eq!(retro.actions_foreground(), Some(1.0));
        assert!(
            !retro.needs_fast_tick(),
            "initial adaptive state snaps without animating"
        );

        // Error state keeps theme fallback even when a frame is present.
        let mut failed = CameraUi::test_fixture(
            CameraOpenAnimation::Retro,
            Duration::ZERO,
            Some("Camera access was denied."),
        );
        let (_, _) = failed.poll();
        assert!(failed.has_error());
        assert_eq!(failed.status_foreground(), None);
        assert_eq!(failed.take_photo_foreground(), None);
        assert_eq!(failed.actions_foreground(), None);
        assert!(!failed.needs_fast_tick());
    }

    #[test]
    fn pill_mix_transition_is_eased_and_reversal_preserves_current_palette() {
        assert_eq!(PILL_TRANSITION_DURATION, Duration::from_millis(220));
        assert_eq!(ease_pill_transition(0.0), 0.0);
        assert!((ease_pill_transition(0.5) - 0.5).abs() < 1e-6);
        assert_eq!(ease_pill_transition(1.0), 1.0);
        assert_eq!(ease_pill_transition(-1.0), 0.0);
        assert_eq!(ease_pill_transition(2.0), 1.0);

        let t0 = Instant::now();
        let mut mix = PillMix::new();
        // First sample snaps directly (no animation across fallback boundaries).
        assert!(!mix.sync(PillInk::Dark, t0));
        assert_eq!(mix.value, 1.0);
        assert!(!mix.animating());
        // Retarget to the dark-video/light-ink palette over 220 ms.
        assert!(mix.sync(PillInk::Light, t0));
        assert!(mix.animating());
        assert!(mix.advance(t0 + Duration::from_millis(110)));
        assert!((mix.value - 0.5).abs() < 0.01, "midpoint {}", mix.value);
        // Interrupt with a reversal: the current intermediate palette must be
        // the new starting point, not a snap back to either endpoint.
        let t1 = t0 + Duration::from_millis(110);
        assert!(mix.sync(PillInk::Dark, t1));
        assert!((mix.value - 0.5).abs() < 0.01);
        assert!(mix.animating());
        assert!(mix.advance(t1 + Duration::from_millis(110)));
        assert!((mix.value - 0.75).abs() < 0.01);
        assert!(mix.animating());
        assert!(mix.advance(t1 + PILL_TRANSITION_DURATION));
        assert_eq!(mix.value, 1.0);
        assert!(!mix.animating());
        assert!(!mix.advance(t1 + Duration::from_secs(1)));
    }

    #[test]
    fn pill_mix_cancel_stops_fallback_animation() {
        let now = Instant::now();
        let mut mix = PillMix::new();
        assert!(!mix.sync(PillInk::Dark, now));
        assert!(mix.sync(PillInk::Light, now));
        assert!(mix.animating());
        assert!(mix.cancel());
        assert!(!mix.animating());
        assert!(!mix.cancel());
        // Re-entering the live state snaps to target without animating.
        assert!(!mix.sync(PillInk::Dark, now));
        assert_eq!(mix.value, 1.0);
        assert!(!mix.animating());
        // A fresh target after re-entry animates normally.
        assert!(mix.sync(PillInk::Light, now));
        assert!(mix.animating());
    }

    #[test]
    fn camera_poll_animates_adaptive_palette_and_stops_when_settled() {
        let (w, h) = (theme::WIDTH as u32, CAMERA_HEIGHT as u32);
        let bright = Arc::new(solid_frame(w, h, [242, 236, 226]));
        let dark = Arc::new(solid_frame(w, h, [16, 17, 20]));
        let mut mode = fixture_mode_with_frame(CameraOpenAnimation::Minimal, bright.clone());
        let (_, _) = mode.poll();
        assert_eq!(mode.status_foreground(), Some(1.0));
        assert!(!mode.needs_fast_tick());

        // Live video changes to dark: targets flip and each pill eases from
        // its current palette (1.0) toward light ink (0.0).
        mode.frame_source = Some(dark);
        mode.rebuild_pixels();
        let (changed, _) = mode.poll();
        assert!(changed);
        assert_eq!(mode.status_ink, PillInk::Light);
        assert_eq!(mode.take_photo_ink, PillInk::Light);
        assert_eq!(mode.actions_ink, PillInk::Light);
        assert_eq!(mode.status_foreground(), Some(1.0));
        assert!(mode.status_mix.animating());
        assert!(mode.take_photo_mix.animating());
        assert!(mode.actions_mix.animating());
        assert!(
            mode.needs_fast_tick(),
            "fast poll schedules transition frames"
        );

        let mid = Instant::now() - Duration::from_millis(110);
        mode.status_mix.started = mid;
        mode.take_photo_mix.started = mid;
        mode.actions_mix.started = mid;
        let (changed, _) = mode.poll();
        assert!(changed);
        let mid_value = mode.status_foreground().expect("adaptive");
        assert!(
            (0.4..=0.62).contains(&mid_value),
            "mid transition mix {mid_value}"
        );
        assert!(mode.needs_fast_tick());

        let done = Instant::now() - PILL_TRANSITION_DURATION;
        mode.status_mix.started = done;
        mode.take_photo_mix.started = done;
        mode.actions_mix.started = done;
        let (changed, _) = mode.poll();
        assert!(changed);
        assert_eq!(mode.status_foreground(), Some(0.0));
        assert_eq!(mode.take_photo_foreground(), Some(0.0));
        assert_eq!(mode.actions_foreground(), Some(0.0));
        assert!(!mode.status_mix.animating());
        assert!(
            !mode.needs_fast_tick(),
            "settled pills stop fast scheduling"
        );

        // Entering error fallback cancels an in-flight transition.
        let mut fallback = fixture_mode_with_frame(CameraOpenAnimation::Minimal, bright);
        let (_, _) = fallback.poll();
        fallback.frame_source = Some(Arc::new(solid_frame(w, h, [16, 17, 20])));
        fallback.rebuild_pixels();
        let (_, _) = fallback.poll();
        assert!(fallback.status_mix.animating());
        fallback.error = Some("Camera access was denied.".to_owned());
        let (changed, _) = fallback.poll();
        assert!(changed);
        assert!(!fallback.status_mix.animating());
        assert_eq!(fallback.status_foreground(), None);
        assert!(!fallback.needs_fast_tick());
    }

    #[test]
    fn retrospective_reveal_uses_ease_in_and_matches_reference_timing() {
        assert_eq!(retro_reveal_progress(0.0), 0.0);
        assert!((retro_reveal_progress(0.14) - 0.5_f32.powf(1.5)).abs() < 1e-5);
        assert_eq!(retro_reveal_progress(0.28), 1.0);
        assert_eq!(retro_reveal_progress(1.0), 1.0);
        assert!(retro_reveal_progress(0.07) < retro_reveal_progress(0.14));
        // Reference aperture fractions: ~0.20 at +100ms, ~0.39 at +150ms,
        // ~0.62 at +200ms.
        assert!((retro_reveal_progress(0.100) - 0.20).abs() < 0.025);
        assert!((retro_reveal_progress(0.150) - 0.39).abs() < 0.025);
        assert!((retro_reveal_progress(0.200) - 0.62).abs() < 0.025);
    }

    #[test]
    fn retrospective_exposure_fades_from_near_black_over_220ms() {
        assert_eq!(retro_exposure_progress(0.0), 0.0);
        assert!((retro_exposure_progress(0.110) - 0.5).abs() < 1e-5);
        assert_eq!(retro_exposure_progress(0.220), 1.0);
        assert_eq!(retro_exposure_progress(1.0), 1.0);
        assert!(retro_exposure_progress(0.055) < 0.25);
    }

    #[test]
    fn iris_seams_slide_with_the_moving_aperture_corners() {
        let (w, h) = (550.0, 348.0);
        let center = [275.0, 174.0];
        let tan22 = std::f32::consts::FRAC_PI_8.tan();
        let seams = iris_seams(w, h, 62.0);
        assert_eq!(seams.len(), 8);
        let find = |nx: f32, ny: f32| {
            seams
                .iter()
                .find(|seam| {
                    (seam.normal[0] - nx).abs() < 1e-3 && (seam.normal[1] - ny).abs() < 1e-3
                })
                .copied()
                .expect("seam for normal")
        };
        // Top vertical seam moves RIGHT: x = center.x + d, starts at the upper
        // end of the right face (center.y - d*tan(pi/8)).
        let top = find(0.0, -1.0);
        assert!((top.origin[0] - (center[0] + 62.0)).abs() < 0.01);
        assert!((top.origin[1] - (center[1] - 62.0 * tan22)).abs() < 0.01);
        assert!((top.end[0] - top.origin[0]).abs() < 1e-3);
        assert!(top.end[1].abs() < 1e-3);
        // Right horizontal seam moves DOWN: y = center.y + d.
        let right = find(1.0, 0.0);
        assert!((right.origin[0] - (center[0] + 62.0 * tan22)).abs() < 0.01);
        assert!((right.origin[1] - (center[1] + 62.0)).abs() < 0.01);
        assert!((right.end[0] - w).abs() < 1e-3);
        assert!((right.end[1] - right.origin[1]).abs() < 1e-3);
        // Bottom vertical seam moves LEFT: x = center.x - d.
        let bottom = find(0.0, 1.0);
        assert!((bottom.origin[0] - (center[0] - 62.0)).abs() < 0.01);
        assert!((bottom.origin[1] - (center[1] + 62.0 * tan22)).abs() < 0.01);
        assert!((bottom.end[0] - bottom.origin[0]).abs() < 1e-3);
        assert!((bottom.end[1] - h).abs() < 1e-3);
        // Left horizontal seam moves UP: y = center.y - d.
        let left = find(-1.0, 0.0);
        assert!((left.origin[0] - (center[0] - 62.0 * tan22)).abs() < 0.01);
        assert!((left.origin[1] - (center[1] - 62.0)).abs() < 0.01);
        assert!(left.end[0].abs() < 1e-3);
        assert!((left.end[1] - left.origin[1]).abs() < 1e-3);
        // Diagonal seams follow the same corner formula.
        let diag_angle = std::f32::consts::FRAC_PI_4;
        let diag = find(diag_angle.cos(), diag_angle.sin());
        assert!((diag.origin[0] - (center[0] - 62.0 * tan22)).abs() < 0.02);
        assert!((diag.origin[1] - (center[1] + 62.0)).abs() < 0.02);
        // d = 125 matches the next reference frame: top seam x = 400.
        let wide = iris_seams(w, h, 125.0);
        let top_wide = wide
            .iter()
            .find(|seam| seam.normal[0].abs() < 1e-3 && (seam.normal[1] + 1.0).abs() < 1e-3)
            .expect("top seam");
        assert!((top_wide.origin[0] - 400.0).abs() < 0.01);
        // Closed rest state: all eight seams start at the center.
        let closed = iris_seams(w, h, 0.0);
        assert_eq!(closed.len(), 8);
        assert!(closed.iter().all(|seam| {
            (seam.origin[0] - center[0]).abs() < 1e-3 && (seam.origin[1] - center[1]).abs() < 1e-3
        }));
    }

    #[test]
    fn iris_geometry_is_closed_at_zero_open_and_empty_when_full() {
        let (w, h) = (860.0, 544.0);
        let max = iris_max_apothem(w, h);
        assert!((max - (430.0 + 272.0) / std::f32::consts::SQRT_2).abs() < 0.01);
        let closed = iris_shape(w, h, 0.0);
        assert!(!closed.is_empty());
        let tiny = iris_shape(w, h, 12.0);
        assert!(!tiny.is_empty());
        let open = iris_shape(w, h, max);
        assert!(open.is_empty());
        let beyond = iris_shape(w, h, max + 50.0);
        assert!(beyond.is_empty());
        assert!(iris_seams(w, h, max).is_empty());
        // Near full, every drawn seam stays finite and inside the viewport;
        // origins that leave the viewport are skipped, and the fully open
        // render is completely empty.
        for d in [30.0, 100.0, max * 0.75, max - 1.0] {
            for seam in iris_seams(w, h, d) {
                assert!(seam.origin[0].is_finite() && seam.origin[1].is_finite());
                assert!(seam.origin[0] >= -0.01 && seam.origin[0] <= w + 0.01);
                assert!(seam.origin[1] >= -0.01 && seam.origin[1] <= h + 0.01);
                assert!(seam.end[0] >= -0.01 && seam.end[0] <= w + 0.01);
                assert!(seam.end[1] >= -0.01 && seam.end[1] <= h + 0.01);
            }
        }
        let half = iris_shape(w, h, max * 0.5);
        assert!(half.ops.len() >= closed.ops.len().saturating_sub(8));
    }

    #[test]
    fn iris_half_plane_clip_and_ray_exit_cover_rect() {
        let rect = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        let clipped = clip_polygon_half_plane(&rect, [1.0, 0.0], 5.0);
        assert_eq!(clipped.len(), 4);
        assert!(clipped.iter().all(|p| p[0] >= 4.999));
        let top = clip_polygon_half_plane(&rect, [0.0, -1.0], -3.0);
        assert!(top.iter().all(|p| p[1] <= 3.001));
        let corner = ray_rect_exit([5.0, 5.0], [1.0, 0.0], 10.0, 10.0).expect("ray");
        assert!((corner[0] - 10.0).abs() < 1e-4);
        let diag = ray_rect_exit([5.0, 5.0], [1.0, 1.0], 10.0, 10.0).expect("diag");
        assert!((diag[0] - 10.0).abs() < 1e-3 && (diag[1] - 10.0).abs() < 1e-3);
        // Origins already outside the viewport are skipped.
        assert!(ray_rect_exit([-1.0, 5.0], [1.0, 0.0], 10.0, 10.0).is_none());
        assert!(ray_rect_exit([10.0, 5.0], [1.0, 0.0], 10.0, 10.0).is_none());
    }

    #[test]
    fn animation_options_match_recording_order_and_filter() {
        assert_eq!(animation_label(CameraOpenAnimation::Retro), "Retro");
        assert_eq!(animation_label(CameraOpenAnimation::Minimal), "Minimal");
        assert_eq!(
            CAMERA_ANIMATION_OPTIONS,
            [CameraOpenAnimation::Minimal, CameraOpenAnimation::Retro]
        );
        assert_eq!(
            filtered_animations(""),
            vec![CameraOpenAnimation::Minimal, CameraOpenAnimation::Retro]
        );
        assert_eq!(
            filtered_animations("min"),
            vec![CameraOpenAnimation::Minimal]
        );
        assert_eq!(filtered_animations("RET"), vec![CameraOpenAnimation::Retro]);
        assert!(filtered_animations("zzz").is_empty());
    }

    #[test]
    fn animation_dropdown_selection_follows_filtered_options() {
        let mut state = CameraSettingsState {
            animation_search: TextEdit::new("min"),
            ..Default::default()
        };
        assert_eq!(
            state.selected_animation(),
            Some(CameraOpenAnimation::Minimal)
        );
        state.animation_selected = 9;
        assert_eq!(
            state.selected_animation(),
            Some(CameraOpenAnimation::Minimal)
        );
        state.animation_search = TextEdit::new("ret");
        assert_eq!(state.selected_animation(), Some(CameraOpenAnimation::Retro));
        state.animation_search = TextEdit::new("zzz");
        assert_eq!(state.selected_animation(), None);
    }

    #[test]
    fn spinners_build_visible_shape_at_non_zero_progress() {
        let arc = spinner_arc_shape(16.0, 0.25, Color::WHITE);
        assert!(!arc.is_empty());
        let radial = spinner_radial_shape(18.0, 0.5, Color::WHITE);
        assert!(!radial.is_empty());
        assert!(radial.ops.len() >= 8);
    }

    #[test]
    #[ignore = "manual visual verification; writes PNG captures to the temp directory"]
    fn visual_fixture_capture() {
        use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
        use std::sync::{Arc, Mutex};

        let Some(gpu) = Gpu::test_headless() else {
            eprintln!("headless GPU unavailable; skipping visual capture");
            return;
        };
        let dir = tempfile::tempdir().expect("tempdir");
        let light = std::env::var_os("ANSA_CAMERA_CHECK_LIGHT").is_some();
        let solid = std::env::var_os("ANSA_CAMERA_CHECK_SOLID").is_some();
        let args = crate::app::LaunchArgs {
            data_dir: dir.path().to_path_buf(),
            data_dir_overridden: false,
            demo: false,
            light,
            glass: !solid,
            startup_smoke: false,
            interaction_smoke: false,
            a11y_fixture: false,
            setup_requested: false,
            fixture_run: true,
        };
        let app = rune::App::new(crate::app::main_spec()).keep_running();
        let handle = app.handle();
        let init_handle = handle.clone();
        let main_window = Arc::new(Mutex::new(None));
        let app = app.init(move || Launcher::new(init_handle.clone(), args, main_window.clone()));
        let (w, h) = (
            (theme::WIDTH + 2.0 * theme::SHELL_MARGIN) as u32,
            (CAMERA_HEIGHT + 2.0 * theme::SHELL_MARGIN) as u32,
        );
        let mut rt = app.headless_runtime((w as f32, h as f32), rune::Env::new(true, 1.0));
        let out = std::env::temp_dir().join(match (light, solid) {
            (true, true) => "ansa-camera-check-light-solid",
            (true, false) => "ansa-camera-check-light",
            (false, true) => "ansa-camera-check-solid",
            (false, false) => "ansa-camera-check",
        });
        std::fs::create_dir_all(&out).expect("output dir");
        let renderer = std::cell::RefCell::new(Renderer::new(&gpu.device, OFFSCREEN_FORMAT));
        let settings_renderer =
            std::cell::RefCell::new(Renderer::new(&gpu.device, OFFSCREEN_FORMAT));
        let target = Offscreen::new(&gpu.device, w, h);
        let capture = |rt: &mut rune::Runtime<Launcher>, name: &str| {
            rt.frame(1.0 / 60.0);
            renderer
                .borrow_mut()
                .render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, rt);
            let rgba = target.read(&gpu.device);
            let image = image::RgbaImage::from_raw(w, h, rgba).expect("rgba frame");
            let path = out.join(format!("{name}.png"));
            image.save(&path).expect("png saved");
            println!("captured {}", path.display());
        };
        fn deliver_fixture(mode: &mut CameraUi) {
            let frame = mode.fixture.as_ref().expect("fixture").frame.clone();
            mode.loading = false;
            mode.devices = vec![CameraDevice {
                id: "synthetic".to_owned(),
                name: "Synthetic Camera".to_owned(),
            }];
            mode.selected = Some("synthetic".to_owned());
            mode.frame_source = Some(frame);
            mode.rebuild_pixels();
        }

        // Search with the Open Camera entry selected.
        handle.update(|s, _tx| {
            s.setup = None;
            s.query = rune::TextEdit::new("open camera");
            s.on_query_changed(&mut Tx::default());
        });
        capture(&mut rt, "01-search");

        // Retro: closed iris loading state.
        handle.update(|s, _tx| {
            s.home.preferences.camera_open_animation = CameraOpenAnimation::Retro;
            s.local.mode = Some(FeatureMode::Camera(CameraUi::test_fixture(
                CameraOpenAnimation::Retro,
                Duration::from_secs(300),
                None,
            )));
        });
        capture(&mut rt, "02-retro-closed");

        // Retro: deliver the fixture frame and capture multiple blade/exposure
        // in-between frames across the ~280 ms opening.
        for elapsed in [40u64, 80, 120, 160, 200, 240] {
            handle.update(move |s, _tx| {
                if let Some(FeatureMode::Camera(mode)) = s.local.mode.as_mut() {
                    deliver_fixture(mode);
                    mode.reveal_started = Some(Instant::now() - Duration::from_millis(elapsed));
                    mode.revealed = false;
                    mode.opened_status_until = Some(Instant::now() + Duration::from_secs(30));
                }
            });
            capture(&mut rt, &format!("03-retro-reveal-{elapsed:03}ms"));
        }
        handle.update(|s, _tx| {
            if let Some(FeatureMode::Camera(mode)) = s.local.mode.as_mut() {
                deliver_fixture(mode);
                mode.reveal_started = Some(Instant::now() - Duration::from_millis(140));
                mode.revealed = false;
            }
        });
        capture(&mut rt, "03-retro-reveal");
        handle.update(|s, _tx| {
            if let Some(FeatureMode::Camera(mode)) = s.local.mode.as_mut() {
                mode.revealed = true;
                mode.opened_status_until = Some(Instant::now() + Duration::from_secs(30));
            }
        });
        capture(&mut rt, "04-retro-open");
        {
            let elements = rt.elements();
            let rect = |key: &str| {
                elements
                    .iter()
                    .find(|element| element.key.as_deref() == Some(key))
                    .unwrap_or_else(|| panic!("missing element {key}"))
                    .rect
            };
            assert!(
                elements
                    .iter()
                    .all(|element| element.key.as_deref() != Some("camera-footer")),
                "the full-width camera footer bar is gone"
            );
            let panel_left = theme::SHELL_MARGIN;
            let panel_right = theme::SHELL_MARGIN + theme::WIDTH;
            let panel_bottom = theme::SHELL_MARGIN + CAMERA_HEIGHT;
            let status = rect("camera-status");
            let take = rect("camera-take-photo");
            let actions = rect("footer-actions");
            println!("camera pill rects: status {status:?}, take {take:?}, actions {actions:?}");
            assert!((status[0] - (panel_left + FLOATING_FOOTER_INSET)).abs() <= 1.0);
            assert!((status[1] + status[3] - (panel_bottom - FLOATING_FOOTER_INSET)).abs() <= 1.0);
            assert!((actions[0] + actions[2] - (panel_right - FLOATING_FOOTER_INSET)).abs() <= 1.0);
            assert!(
                (actions[1] + actions[3] - (panel_bottom - FLOATING_FOOTER_INSET)).abs() <= 1.0
            );
            assert!((status[1] - take[1]).abs() <= 0.6);
            assert!((take[1] - actions[1]).abs() <= 0.6);
            assert!((status[3] - 36.0).abs() <= 0.6);
            assert!((take[3] - 36.0).abs() <= 0.6);
            assert!((actions[3] - 36.0).abs() <= 0.6);
            assert!(((actions[0] - (take[0] + take[2])) - 8.0).abs() <= 1.0);
            assert!(
                take[0] > status[0] + status[2],
                "Take Photo pill follows status pill"
            );
        }

        // Camera actions popup.
        handle.update(|s, _tx| {
            crate::input::toggle_actions(s, &mut Tx::default());
        });
        capture(&mut rt, "05-retro-actions");
        {
            let elements = rt.elements();
            let panel = elements
                .iter()
                .find(|element| element.key.as_deref() == Some("action-panel"))
                .expect("camera actions panel")
                .rect;
            let panel_right = theme::SHELL_MARGIN + theme::WIDTH;
            let panel_bottom = theme::SHELL_MARGIN + CAMERA_HEIGHT;
            assert!(
                (panel[0] + panel[2] - (panel_right - FLOATING_FOOTER_INSET)).abs() <= 1.0,
                "actions panel uses the standard right inset"
            );
            assert!(
                (panel[1] + panel[3] - (panel_bottom - (FLOATING_FOOTER_INSET + 40.0))).abs()
                    <= 1.0,
                "actions panel uses the standard bottom anchor"
            );
        }
        handle.update(|s, _tx| {
            s.panel = None;
            if let Some(FeatureMode::Camera(mode)) = s.local.mode.as_mut() {
                mode.photo_feedback = Some(PhotoFeedback::Saved(PathBuf::from(
                    r"C:\Users\abhir\Pictures\ansa-camera-2026-12-25-15-04-00.png",
                )));
            }
            crate::input::toggle_actions(s, &mut Tx::default());
        });
        capture(&mut rt, "05b-retro-actions-saved");
        handle.update(|s, _tx| {
            s.panel = None;
            s.close_camera(&mut Tx::default());
        });

        // Minimal loading and open.
        handle.update(|s, _tx| {
            s.home.preferences.camera_open_animation = CameraOpenAnimation::Minimal;
            s.local.mode = Some(FeatureMode::Camera(CameraUi::test_fixture(
                CameraOpenAnimation::Minimal,
                Duration::from_secs(300),
                None,
            )));
        });
        capture(&mut rt, "06-minimal-loading");
        handle.update(|s, _tx| {
            if let Some(FeatureMode::Camera(mode)) = s.local.mode.as_mut() {
                deliver_fixture(mode);
                mode.revealed = true;
                mode.reveal_started = Some(Instant::now() - Duration::from_secs(1));
            }
        });
        capture(&mut rt, "07-minimal-open");
        handle.update(|s, _tx| {
            s.close_camera(&mut Tx::default());
        });

        // Error state on the preview.
        handle.update(|s, _tx| {
            if let Some(FeatureMode::Camera(mode)) = s.local.mode.as_mut() {
                mode.loading = false;
                mode.error = Some(
                    "Camera access was denied. Allow desktop apps to access your camera."
                        .to_owned(),
                );
            } else {
                let mut mode = CameraUi::test_fixture(
                    CameraOpenAnimation::Retro,
                    Duration::ZERO,
                    Some("Camera access was denied. Allow desktop apps to access your camera."),
                );
                mode.loading = false;
                mode.error = Some(
                    "Camera access was denied. Allow desktop apps to access your camera."
                        .to_owned(),
                );
                s.local.mode = Some(FeatureMode::Camera(mode));
            }
        });
        capture(&mut rt, "07b-error");
        handle.update(|s, _tx| {
            s.local.mode = None;
            s.sync_window_height(&mut Tx::default());
        });

        // Adaptive camera pill foreground: bright, dark and mixed fixtures.
        let (fw, fh) = (theme::WIDTH as u32, CAMERA_HEIGHT as u32);
        for (name, frame, expected) in [
            (
                "07c-adaptive-bright",
                solid_frame(fw, fh, [242, 236, 226]),
                (PillInk::Dark, PillInk::Dark, PillInk::Dark),
            ),
            (
                "07d-adaptive-dark",
                solid_frame(fw, fh, [16, 17, 20]),
                (PillInk::Light, PillInk::Light, PillInk::Light),
            ),
            (
                "07e-adaptive-mixed",
                split_frame(fw, fh, fw / 2, [16, 17, 20], [242, 236, 226]),
                (PillInk::Light, PillInk::Dark, PillInk::Dark),
            ),
        ] {
            let frame = Arc::new(frame);
            let inks = Arc::new(Mutex::new(None));
            let inks_slot = inks.clone();
            handle.update(move |s, _tx| {
                let mut mode = fixture_mode_with_frame(CameraOpenAnimation::Minimal, frame);
                let _ = mode.poll();
                *inks_slot.lock().expect("inks") =
                    Some((mode.status_ink, mode.take_photo_ink, mode.actions_ink));
                s.local.mode = Some(FeatureMode::Camera(mode));
            });
            capture(&mut rt, name);
            assert_eq!(
                *inks.lock().expect("inks"),
                Some(expected),
                "expected adaptive ink state for {name}"
            );
        }
        // Mid-transition capture: bright -> dark fixture paused halfway through
        // the eased palette blend.
        {
            let bright = Arc::new(solid_frame(fw, fh, [242, 236, 226]));
            let dark = Arc::new(solid_frame(fw, fh, [16, 17, 20]));
            let mid_mix = Arc::new(Mutex::new(None));
            let mid_slot = mid_mix.clone();
            handle.update(move |s, _tx| {
                let mut mode =
                    fixture_mode_with_frame(CameraOpenAnimation::Minimal, bright.clone());
                let _ = mode.poll();
                mode.frame_source = Some(dark.clone());
                mode.rebuild_pixels();
                let _ = mode.poll();
                let mid = Instant::now() - Duration::from_millis(110);
                mode.status_mix.started = mid;
                mode.take_photo_mix.started = mid;
                mode.actions_mix.started = mid;
                let _ = mode.poll();
                *mid_slot.lock().expect("mid mix") = mode.status_foreground();
                s.local.mode = Some(FeatureMode::Camera(mode));
            });
            capture(&mut rt, "07f-adaptive-mid-transition");
            let mid = mid_mix.lock().expect("mid mix").expect("adaptive mid");
            assert!(
                (0.35..=0.65).contains(&mid),
                "mid transition mix should be near half, got {mid}"
            );
        }
        handle.update(|s, _tx| {
            s.local.mode = None;
            s.sync_window_height(&mut Tx::default());
        });

        // Configure Command surface from the search Actions popup.
        handle.update(|s, _tx| {
            s.home.preferences.camera_open_animation = CameraOpenAnimation::Retro;
            s.query = rune::TextEdit::new("open camera");
            s.on_query_changed(&mut Tx::default());
            crate::input::toggle_actions(s, &mut Tx::default());
        });
        capture(&mut rt, "08-search-actions");
        handle.update(|s, _tx| {
            s.panel = None;
            s.open_camera_settings(&mut Tx::default());
        });
        let (sw, sh) = (
            crate::settings::SETTINGS_WINDOW_WIDTH as u32,
            crate::settings::SETTINGS_WINDOW_HEIGHT as u32,
        );
        let settings_target = Offscreen::new(&gpu.device, sw, sh);
        rt.frame(1.0 / 60.0);
        let capture_settings = |rt: &mut rune::Runtime<Launcher>, name: &str| {
            rt.with_window("settings", |w| {
                w.frame(1.0 / 60.0);
                settings_renderer.borrow_mut().render_runtime_to_offscreen(
                    &gpu.device,
                    &gpu.queue,
                    &settings_target,
                    w,
                );
                let rgba = settings_target.read(&gpu.device);
                let image = image::RgbaImage::from_raw(sw, sh, rgba).expect("settings rgba");
                let path = out.join(format!("{name}.png"));
                image.save(&path).expect("settings png saved");
                println!("captured {}", path.display());
            })
            .expect("settings window open");
        };
        capture_settings(&mut rt, "09-settings-extensions");
        rt.with_window("settings", |w| {
            w.update(|s, tx| s.open_camera_animation_menu(tx));
        })
        .expect("settings window open");
        capture_settings(&mut rt, "10-settings-extensions-dropdown");
        rt.with_window("settings", |w| {
            w.update(|s, tx| {
                s.set_camera_open_animation(CameraOpenAnimation::Minimal);
                tx.focus("camera-animation-combo", false);
            });
        })
        .expect("settings window open");
        capture_settings(&mut rt, "11-settings-extensions-minimal");
        rt.with_window("settings", |w| {
            w.update(|_s, tx| tx.close_window());
            w.frame(1.0 / 60.0);
        })
        .expect("settings window open");
        capture(&mut rt, "12-return-search");

        // Closing the camera via Back restores the selected Open Camera query.
        handle.update(|s, _tx| {
            let selected_id = s
                .engine
                .selected()
                .map(|command| command.id.as_str().to_owned());
            let selected_index = s.engine.selected_index();
            let mut mode =
                CameraUi::test_fixture(CameraOpenAnimation::Minimal, Duration::ZERO, None);
            mode.return_state = Some(CameraReturnState {
                query: s.query.text.clone(),
                selected_id,
                selected_index,
                home_selected: s.home_selected,
            });
            s.query = rune::TextEdit::new("");
            s.engine.set_query("");
            s.local.mode = Some(FeatureMode::Camera(mode));
        });
        capture(&mut rt, "13-return-from-camera");
        handle.update(|s, _tx| {
            s.close_camera(&mut Tx::default());
        });
        capture(&mut rt, "14-return-search-after-camera");
    }

    #[test]
    fn fixture_poll_drives_retro_iris_and_minimal_direct_reveal() {
        let mut retro = CameraUi::test_fixture(CameraOpenAnimation::Retro, Duration::ZERO, None);
        assert!(retro.needs_fast_tick());
        assert_eq!(retro.iris_apothem(), Some(0.0));
        let (changed, status) = retro.poll();
        assert!(changed && status.is_none());
        assert!(retro.pixels.is_some());
        assert!(!retro.revealed);
        assert!(retro.iris_apothem().is_some());
        assert!(retro.retro_exposure_overlay().is_some());
        assert!(retro.needs_fast_tick());
        assert!(retro.show_opened_status());
        // Force the 280 ms reveal to elapse; the iris and exposure scrim
        // disappear and the success status later expires too.
        retro.reveal_started = Some(Instant::now() - Duration::from_millis(400));
        let (changed, _) = retro.poll();
        assert!(changed);
        assert!(retro.revealed);
        assert!(retro.iris_apothem().is_none());
        assert!(retro.retro_exposure_overlay().is_none());
        assert!(!retro.needs_fast_tick());
        retro.opened_status_until = Some(Instant::now() - Duration::from_millis(1));
        let (changed, _) = retro.poll();
        assert!(changed);
        assert!(!retro.show_opened_status());

        let mut minimal =
            CameraUi::test_fixture(CameraOpenAnimation::Minimal, Duration::ZERO, None);
        assert!(minimal.needs_fast_tick());
        let (changed, _) = minimal.poll();
        assert!(changed);
        assert!(minimal.pixels.is_some());
        assert!(minimal.revealed);
        assert!(minimal.iris_apothem().is_none());
        assert!(minimal.retro_exposure_overlay().is_none());
        assert!(!minimal.needs_fast_tick());
        assert!(!minimal.show_opened_status());

        let mut failed = CameraUi::test_fixture(
            CameraOpenAnimation::Retro,
            Duration::ZERO,
            Some("Camera access was denied."),
        );
        let (changed, _) = failed.poll();
        assert!(changed);
        assert!(failed.has_error());
        assert!(failed.pixels.is_none());
        assert!(!failed.needs_fast_tick());
        assert!(failed.can_retry());
        assert_eq!(failed.iris_apothem(), None);
    }

    #[test]
    fn synthetic_fixture_frame_is_valid_rgba() {
        let frame = synthetic_frame();
        assert_eq!(frame.rgba.len(), (frame.width * frame.height * 4) as usize);
        assert!(frame_pixels(&frame, true).is_some());
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("synthetic.png");
        save_frame_png(&frame, true, &path).expect("synthetic png saves");
        assert!(path.is_file());
    }
}
