//! Native summon policy for the macOS and Linux GPUI window.
//!
//! Native callbacks send an intent only. Window operations and focus
//! observation run on the GPUI thread; logical text focus is not OS focus.

use ansa_onboarding::ProbeOutcome;
use ansa_platform_api::{
    host_lifecycle::{FocusOutcome, HostBackend, HostLifecycle, PositionOutcome},
    hotkey::{HotkeyBinding, HotkeyError, HotkeyRegistration, HotkeyStatus},
};
use gpui::{App, Context, Window, WindowHandle};
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::Launcher;

pub(crate) struct NativeHost {
    pub(crate) lifecycle: HostLifecycle,
    pub(crate) registration: Option<HotkeyRegistration>,
    pub(crate) registration_error: Option<HotkeyError>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) window_shortcuts: BTreeMap<String, HotkeyRegistration>,
    focus: Option<FocusOutcome>,
    focus_request: u64,
    position: PositionOutcome,
    #[cfg(target_os = "linux")]
    pub(crate) x11_work_area: Option<ansa_platform_api::host_lifecycle::WorkArea>,
}

impl NativeHost {
    pub(crate) fn new() -> Self {
        let lifecycle = HostLifecycle::current();
        Self {
            lifecycle,
            registration: None,
            registration_error: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            window_shortcuts: BTreeMap::new(),
            focus: None,
            focus_request: 0,
            position: lifecycle.positioning(),
            #[cfg(target_os = "linux")]
            x11_work_area: None,
        }
    }

    pub(crate) fn hotkey_registered(&self) -> bool {
        self.registration
            .as_ref()
            .is_some_and(|registration| registration.status() == HotkeyStatus::Registered)
    }

    pub(crate) fn shortcut_probe(&self) -> ProbeOutcome {
        if self.hotkey_registered() {
            ProbeOutcome::Available
        } else {
            match &self.registration_error {
                Some(HotkeyError::Unsupported(_)) => ProbeOutcome::Unsupported,
                Some(HotkeyError::Conflict(_)) => ProbeOutcome::Conflict {
                    source: "The desktop or another application".into(),
                },
                _ => ProbeOutcome::Denied {
                    reason: self
                        .hotkey_notice()
                        .unwrap_or_else(|| "Global shortcut registration has not succeeded".into()),
                },
            }
        }
    }

    fn binding(&self) -> HotkeyBinding {
        self.registration
            .as_ref()
            .map_or(HotkeyBinding::DEFAULT, HotkeyRegistration::binding)
    }

    pub(crate) fn hotkey_notice(&self) -> Option<String> {
        let chord = self.binding().display(self.lifecycle.backend);
        if let Some(error) = &self.registration_error {
            return Some(format!("{chord} unavailable: {error}"));
        }
        match self.registration.as_ref().map(HotkeyRegistration::status) {
            Some(HotkeyStatus::Degraded(reason) | HotkeyStatus::Unsupported(reason)) => {
                Some(format!("{chord} unavailable: {reason}"))
            }
            Some(HotkeyStatus::Suspended) => {
                Some(format!("{chord} suspended — use the desktop window"))
            }
            Some(HotkeyStatus::Registered) | None => None,
        }
    }

    pub(crate) fn dismiss_fallback(&self) -> &'static str {
        if self.hotkey_registered() {
            "This session cannot safely hide the launcher; use the window switcher or Ctrl+Q"
        } else {
            "Global summon unavailable — use the desktop window or Ctrl+Q to quit"
        }
    }

    pub(crate) fn summon_detail(&self) -> String {
        let backend = self.lifecycle.backend;
        let chord = self.binding().display(backend);
        let route = self.hotkey_notice().unwrap_or_else(|| {
            if self.hotkey_registered() {
                let use_for = if self.lifecycle.can_hide_retained() {
                    "show/hide"
                } else {
                    "show/focus only"
                };
                format!("{chord} registered ({use_for})")
            } else {
                "No live global shortcut".into()
            }
        });
        let focus = match self.focus {
            Some(FocusOutcome::Verified) => "keyboard focus observed",
            Some(FocusOutcome::Denied) => "keyboard focus not observed before the deadline",
            Some(FocusOutcome::Unsupported) => "programmatic focus unsupported",
            _ if matches!(
                backend,
                HostBackend::Wayland | HostBackend::Headless | HostBackend::Other
            ) =>
            {
                "programmatic focus unsupported"
            }
            _ => "no confirmed programmatic focus result",
        };
        let position = match self.position {
            PositionOutcome::Verified(_) => "launcher observed inside the selected work area",
            PositionOutcome::Unsupported(reason) | PositionOutcome::Degraded(reason) => reason,
            PositionOutcome::Skipped => "no native placement result",
        };
        let dismissal = if backend == HostBackend::X11 {
            "Root Escape dismisses the launcher and checks focus return to the captured window."
        } else {
            "Verified focus restoration is unavailable on this desktop."
        };
        format!(
            "{} · {route}. Focus: {focus}. Placement: {position}. {dismissal} Use the desktop window if summon is unavailable.",
            backend.label(),
        )
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn set_macos_visible(
        &self,
        window: &Window,
        visible: bool,
    ) -> Result<(), &'static str> {
        use raw_window_handle::HasWindowHandle;
        // GPUI has an inherent Window::window_handle that returns
        // AnyWindowHandle, so name the raw-window-handle trait explicitly.
        self.lifecycle.set_macos_visible(
            HasWindowHandle::window_handle(window)
                .map_err(|_| "AppKit window handle unavailable")?,
            visible,
        )
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(crate) fn clear_focus(&mut self) {
        self.focus_request = self.focus_request.wrapping_add(1);
        self.focus = None;
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn x11_state(&self) -> Result<(bool, bool), String> {
        self.lifecycle
            .x11_launcher_state(crate::shell::LAUNCHER_APP_ID)
    }

    #[cfg(not(target_os = "linux"))]
    fn is_focused(&self, window: &Window) -> bool {
        #[cfg(target_os = "macos")]
        {
            use raw_window_handle::HasWindowHandle;
            HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|handle| self.lifecycle.macos_is_focused(handle).ok())
                .unwrap_or(false)
        }
        #[cfg(not(target_os = "macos"))]
        {
            window.is_window_active()
        }
    }
}

fn request_focus(
    this: &mut Launcher,
    window: &mut Window,
    cx: &mut Context<Launcher>,
) -> Option<u64> {
    if !matches!(
        this.native_host.lifecycle.backend,
        HostBackend::MacOs | HostBackend::X11
    ) {
        // No Wayland activation token from a user-mediated portal route.
        this.native_host.focus = Some(FocusOutcome::Unsupported);
        cx.notify();
        return None;
    }
    this.on_launcher_summon(window, cx);
    #[cfg(target_os = "macos")]
    {
        use raw_window_handle::HasWindowHandle;
        this.native_host.position = match HasWindowHandle::window_handle(window) {
            Ok(handle) => this.native_host.lifecycle.position_macos(
                handle,
                f64::from(crate::visual::with_gutter(crate::home::WIDTH)),
                f64::from(crate::visual::with_gutter(this.launcher_height())),
                f64::from(crate::visual::with_gutter(crate::home::EXPANDED_HEIGHT)),
            ),
            Err(_) => PositionOutcome::Unsupported("AppKit window handle unavailable"),
        };
        if !this.visible {
            if let Err(error) = this.native_host.set_macos_visible(window, true) {
                this.status = format!("Cannot show launcher: {error}");
                cx.notify();
                return None;
            }
            this.visible = true;
        }
        cx.activate(true);
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(work) = this.native_host.lifecycle.x11_work_area() {
            this.native_host.x11_work_area = Some(work);
        }
        // Openbox and other reparenting window managers apply their own
        // placement while mapping the client. Reassert the anchor on the two
        // frames after activation, not on a timer.
        reanchor_x11(this, window);
        schedule_reanchor(cx.entity(), 2, window);
    }
    this.native_host.focus_request = this.native_host.focus_request.wrapping_add(1);
    this.native_host.focus = None;
    window.activate_window();
    #[cfg(target_os = "linux")]
    {
        // Openbox applies its placement during the map, after the pre-map
        // anchor; reassert on this frame and the next few settled frames.
        reanchor_x11(this, window);
        schedule_reanchor(cx.entity(), 4, window);
    }
    this.restore_launcher_focus(window, cx);
    cx.notify();
    Some(this.native_host.focus_request)
}

#[cfg(target_os = "linux")]
pub(crate) fn reanchor_x11(this: &mut Launcher, window: &Window) {
    let Some(work) = this.native_host.x11_work_area else {
        return;
    };
    let scale = f64::from(window.scale_factor());
    #[cfg(target_os = "linux")]
    eprintln!(
        "DBG reanchor visible={} height={} x11={:?}",
        this.visible,
        this.launcher_height(),
        this.native_host.x11_state()
    );
    if let Err(error) = this.native_host.lifecycle.position_x11_launcher(
        crate::shell::LAUNCHER_APP_ID,
        work,
        f64::from(crate::visual::with_gutter(crate::home::WIDTH)) * scale,
        f64::from(crate::visual::with_gutter(this.launcher_height())) * scale,
        f64::from(crate::visual::with_gutter(crate::home::EXPANDED_HEIGHT)) * scale,
    ) {
        eprintln!("Launcher anchor: {error}");
    }
}

#[cfg(target_os = "linux")]
fn schedule_reanchor(entity: gpui::Entity<Launcher>, frames: u8, window: &mut Window) {
    if frames == 0 {
        return;
    }
    window.on_next_frame(move |window, cx| {
        entity.update(cx, |this, _| reanchor_x11(this, window));
        schedule_reanchor(entity.clone(), frames - 1, window);
    });
}

async fn observe_focus(handle: WindowHandle<Launcher>, request: u64, cx: &mut gpui::AsyncApp) {
    // AppKit and X11 can report the change on a later event-loop turn.
    // Never treat the activation request itself or an elapsed timer as proof.
    for attempt in 1..=4 {
        cx.background_executor()
            .timer(Duration::from_millis(75))
            .await;
        let done = handle.update(cx, |this, _window, cx| {
            if this.native_host.focus_request != request {
                return true;
            }
            #[cfg(target_os = "linux")]
            let active = this.native_host.x11_state().is_ok_and(|(visible, active)| {
                this.visible = visible;
                active
            });
            #[cfg(not(target_os = "linux"))]
            let active = this.native_host.is_focused(_window);
            if active || attempt == 4 {
                #[cfg(target_os = "linux")]
                if active {
                    // The window manager's map-time placement lands before the
                    // first observed activation; restore the stored anchor here
                    // rather than trusting the pre-map request.
                    reanchor_x11(this, _window);
                }
                let outcome = this.native_host.lifecycle.focus_outcome(true, active);
                this.native_host.focus = Some(outcome);
                if outcome != FocusOutcome::Verified {
                    this.status =
                        "Launcher focus was not observed — select its desktop window".into();
                }
                cx.notify();
                true
            } else {
                false
            }
        });
        if !matches!(done, Ok(false)) {
            break;
        }
    }
}

pub(crate) fn open_from_desktop(cx: &mut App, handle: WindowHandle<Launcher>) {
    if let Ok(Some(request)) = handle.update(cx, request_focus) {
        cx.spawn(async move |cx| observe_focus(handle, request, cx).await)
            .detach();
    }
}

pub(crate) fn install_summon(cx: &mut App, handle: WindowHandle<Launcher>, binding: HotkeyBinding) {
    // A rapid show/hide press can arrive while the previous summon is still
    // completing its focus observation; one slot would silently drop it.
    let (sender, receiver) = async_channel::bounded(8);
    let mut registration = HotkeyRegistration::suspended(binding, move |event| {
        let _ = sender.try_send((Instant::now(), event));
    });
    let _ = handle.update(cx, |this, _, cx| {
        this.native_host.registration_error = registration.resume().err();
        this.native_host.registration = Some(registration);
        cx.notify();
    });
    cx.spawn(async move |cx| {
        while let Ok((captured_at, event)) = receiver.recv().await {
            // A remap or compositor stall can delay the next loop turn for
            // several seconds; still act on a user-initiated summon rather
            // than silently dropping it.
            if captured_at.elapsed() > Duration::from_secs(6) {
                continue;
            }
            #[cfg(target_os = "linux")]
            let placement = cx
                .background_executor()
                .spawn(async {
                    use ansa_platform_api::window::management::{
                        capture_x11_placement_target, x11_command_ids,
                    };
                    (
                        capture_x11_placement_target().ok().flatten(),
                        x11_command_ids().unwrap_or_default(),
                    )
                })
                .await;
            let request = handle.update(cx, |this, window, cx| {
                #[cfg(target_os = "linux")]
                eprintln!(
                    "DBG summon update visible={} x11={:?} query={:?}",
                    this.visible,
                    this.native_host.x11_state(),
                    this.engine.query()
                );
                if captured_at.elapsed() > Duration::from_secs(6)
                    || !this
                        .native_host
                        .registration
                        .as_ref()
                        .is_some_and(|host| host.accepts(event))
                    || this.capture_active_shortcut(cx)
                {
                    return None;
                }
                #[cfg(target_os = "linux")]
                {
                    if let Ok((visible, active)) = this.native_host.x11_state() {
                        this.visible = visible;
                        if active {
                            this.dismiss(true, window, cx);
                            return None;
                        }
                        if let Err(error) = this
                            .native_host
                            .lifecycle
                            .x11_launcher_follow_workspace(crate::shell::LAUNCHER_APP_ID)
                        {
                            this.status = format!("Cannot summon ANSA on this workspace: {error}");
                            cx.notify();
                            return None;
                        }
                    }
                    this.remember_x11_placement_target(placement.0, placement.1, cx);
                }
                #[cfg(target_os = "macos")]
                if this.visible && this.native_host.is_focused(window) {
                    this.dismiss(true, window, cx);
                    return None;
                }
                #[cfg(target_os = "macos")]
                this.remember_macos_placement_target(cx);
                let result = request_focus(this, window, cx);
                #[cfg(target_os = "linux")]
                eprintln!(
                    "DBG request_focus result={result:?} visible={}",
                    this.visible
                );
                result
            });
            match request {
                Ok(Some(request)) => observe_focus(handle, request, cx).await,
                Ok(None) => {}
                Err(_) => break,
            }
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simulated_host(backend: HostBackend) -> NativeHost {
        let lifecycle = HostLifecycle { backend };
        NativeHost {
            lifecycle,
            registration: None,
            registration_error: None,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            window_shortcuts: BTreeMap::new(),
            focus: None,
            focus_request: 0,
            position: lifecycle.positioning(),
            #[cfg(target_os = "linux")]
            x11_work_area: None,
        }
    }

    #[test]
    fn wayland_reports_unsupported_without_registration_or_focus_claim() {
        let mut host = simulated_host(HostBackend::Wayland);
        host.registration_error = Some(HotkeyError::Unsupported("No portal client"));
        assert_eq!(host.shortcut_probe(), ProbeOutcome::Unsupported);
        assert!(!host.hotkey_registered());
        assert!(host.dismiss_fallback().contains("desktop window"));
        let detail = host.summon_detail();
        assert!(detail.contains("programmatic focus unsupported"));
        assert!(detail.contains("No portal client"));
    }

    #[test]
    fn failed_appkit_registration_keeps_desktop_fallback() {
        let mut host = simulated_host(HostBackend::MacOs);
        host.registration_error = Some(HotkeyError::Conflict(HotkeyBinding::DEFAULT));
        assert!(matches!(
            host.shortcut_probe(),
            ProbeOutcome::Conflict { .. }
        ));
        assert!(!host.hotkey_registered());
        assert!(host.dismiss_fallback().contains("desktop window"));
        assert!(!host.summon_detail().contains("keyboard focus observed"));
    }
}
