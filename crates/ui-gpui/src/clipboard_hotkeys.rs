//! Global clipboard shortcut lifecycle.
//!
//! Owns two additional `HotkeyRegistration`s (clipboard history and sequential
//! paste) alongside the existing launcher summon registration. Native
//! callbacks only enqueue a bounded intent; all service work happens on the
//! GPUI thread through the existing clipboard methods.

use std::time::{Duration, Instant};

use ansa_platform_api::hotkey::{HotkeyBinding, HotkeyEvent, HotkeyRegistration, HotkeyStatus};
use ansa_storage::{SettingKey, SettingValue};
use gpui::{Context, Window};

use crate::Launcher;
use crate::feature_mode::{load_clipboard_settings, unix_now};
use crate::shell_view::QuickScope;

/// Which clipboard global shortcut is being managed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipboardShortcutKind {
    /// Open clipboard history.
    History,
    /// Paste the next clipboard entry sequentially.
    Sequential,
}

impl ClipboardShortcutKind {
    pub(crate) const ALL: [Self; 2] = [Self::History, Self::Sequential];

    pub(crate) const fn setting_key(self) -> SettingKey {
        match self {
            Self::History => SettingKey::ClipboardHistoryShortcut,
            Self::Sequential => SettingKey::ClipboardSequentialShortcut,
        }
    }

    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::History => "Clipboard history",
            Self::Sequential => "Paste sequentially",
        }
    }
}

type ShortcutEvent = (ClipboardShortcutKind, Instant, HotkeyEvent);

#[derive(Debug)]
pub(crate) struct ShortcutSlot {
    pub(crate) binding: HotkeyBinding,
    pub(crate) registration: Option<HotkeyRegistration>,
    pub(crate) error: Option<String>,
}

impl ShortcutSlot {
    fn suspended(binding: HotkeyBinding) -> Self {
        Self {
            binding,
            registration: None,
            error: None,
        }
    }
}

/// State retained on the UI launcher for clipboard global shortcuts.
pub(crate) struct ClipboardHotkeys {
    history: ShortcutSlot,
    sequential: ShortcutSlot,
    sender: async_channel::Sender<ShortcutEvent>,
    receiver: Option<async_channel::Receiver<ShortcutEvent>>,
    installed: bool,
    worker_started: bool,
}

impl std::fmt::Debug for ClipboardHotkeys {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardHotkeys")
            .field("history", &self.history)
            .field("sequential", &self.sequential)
            .field("installed", &self.installed)
            .field("worker_started", &self.worker_started)
            .finish()
    }
}

impl Default for ClipboardHotkeys {
    fn default() -> Self {
        let (sender, receiver) = async_channel::bounded(16);
        Self {
            history: ShortcutSlot::suspended(
                HotkeyBinding::parse("Ctrl+Shift+V").unwrap_or(HotkeyBinding::DEFAULT),
            ),
            sequential: ShortcutSlot::suspended(
                HotkeyBinding::parse("Ctrl+Shift+Alt+V").unwrap_or(HotkeyBinding::DEFAULT),
            ),
            sender,
            receiver: Some(receiver),
            installed: false,
            worker_started: false,
        }
    }
}

impl ClipboardHotkeys {
    pub(crate) fn slot(&self, kind: ClipboardShortcutKind) -> &ShortcutSlot {
        match kind {
            ClipboardShortcutKind::History => &self.history,
            ClipboardShortcutKind::Sequential => &self.sequential,
        }
    }

    pub(crate) fn slot_mut(&mut self, kind: ClipboardShortcutKind) -> &mut ShortcutSlot {
        match kind {
            ClipboardShortcutKind::History => &mut self.history,
            ClipboardShortcutKind::Sequential => &mut self.sequential,
        }
    }

    /// Whether `event` belongs to the live registration for `kind`.
    pub(crate) fn accepts(&self, kind: ClipboardShortcutKind, event: HotkeyEvent) -> bool {
        self.slot(kind)
            .registration
            .as_ref()
            .is_some_and(|registration| {
                registration.accepts(event) && registration.status() == HotkeyStatus::Registered
            })
    }

    /// User-facing error/unavailable state for a shortcut, if any.
    pub(crate) fn error(&self, kind: ClipboardShortcutKind) -> Option<String> {
        let slot = self.slot(kind);
        if let Some(error) = &slot.error {
            return Some(error.clone());
        }
        match slot.registration.as_ref().map(HotkeyRegistration::status) {
            Some(HotkeyStatus::Registered) => None,
            None => Some("global shortcut manager is not initialized".to_owned()),
            Some(HotkeyStatus::Suspended) => {
                Some("shortcut is not registered right now".to_owned())
            }
            Some(HotkeyStatus::Degraded(reason) | HotkeyStatus::Unsupported(reason)) => {
                Some(reason.to_owned())
            }
        }
    }

    /// Releases every live clipboard shortcut registration.
    pub(crate) fn suspend_all(&mut self) {
        for kind in ClipboardShortcutKind::ALL {
            if let Some(registration) = self.slot_mut(kind).registration.as_mut() {
                registration.suspend();
            }
        }
    }
}

impl Drop for ClipboardHotkeys {
    fn drop(&mut self) {
        self.suspend_all();
    }
}

fn parse_shortcut(value: &str) -> Result<HotkeyBinding, String> {
    HotkeyBinding::parse(value).map_err(|error| format!("Invalid shortcut: {error}"))
}

impl Launcher {
    /// Install both clipboard global shortcuts once the launcher window exists.
    ///
    /// The launcher summon registration is already active before this runs, so
    /// selecting the same chord here produces a real native conflict instead of
    /// silently stealing or shadowing the summon shortcut.
    pub(crate) fn install_clipboard_hotkeys(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.local.clipboard_hotkeys.installed {
            return;
        }
        ansa_clipboard::cleanup_clipboard_temp_files();
        self.local.ocr_availability = ansa_clipboard::ocr_availability().summary();
        if let Some(driver) = self.driver.as_ref() {
            self.local.clipboard_settings = load_clipboard_settings(driver);
        }
        // Receiver is taken once; a second call is harmless.
        if !self.local.clipboard_hotkeys.worker_started
            && let Some(receiver) = self.local.clipboard_hotkeys.receiver.take()
        {
            self.local.clipboard_hotkeys.worker_started = true;
            cx.spawn_in(window, async move |this, cx| {
                while let Ok((kind, at, event)) = receiver.recv().await {
                    // A stalled UI must not fire a stale clipboard action later.
                    if at.elapsed() > Duration::from_secs(2) {
                        continue;
                    }
                    let handled = this.update_in(cx, |this, window, cx| {
                        if !this.local.clipboard_hotkeys.accepts(kind, event) {
                            return;
                        }
                        this.handle_clipboard_hotkey(kind, window, cx);
                    });
                    if handled.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        let configured = [
            (
                ClipboardShortcutKind::History,
                self.local.clipboard_settings.history_shortcut.clone(),
            ),
            (
                ClipboardShortcutKind::Sequential,
                self.local.clipboard_settings.sequential_shortcut.clone(),
            ),
        ];
        for (kind, raw) in configured {
            let sender = self.local.clipboard_hotkeys.sender.clone();
            let (binding, parse_error) = match parse_shortcut(&raw) {
                Ok(binding) => (binding, None),
                Err(error) => (
                    kind.setting_key()
                        .default_value()
                        .shortcut_binding()
                        .unwrap_or(HotkeyBinding::DEFAULT),
                    Some(error),
                ),
            };
            let mut registration = HotkeyRegistration::suspended(binding, move |event| {
                let _ = sender.try_send((kind, Instant::now(), event));
            });
            let resume_error = if parse_error.is_none() {
                registration.resume().err().map(|error| error.to_string())
            } else {
                None
            };
            let slot = self.local.clipboard_hotkeys.slot_mut(kind);
            slot.binding = binding;
            slot.error = parse_error.or(resume_error);
            slot.registration = Some(registration);
        }
        self.local.clipboard_hotkeys.installed = true;
        cx.notify();
    }

    /// User-facing error for a clipboard shortcut, if unavailable/conflicting.
    pub(crate) fn clipboard_shortcut_error(&self, kind: ClipboardShortcutKind) -> Option<String> {
        self.local.clipboard_hotkeys.error(kind)
    }

    /// Validate a proposed clipboard shortcut before committing it.
    pub(crate) fn validate_clipboard_shortcut(
        &self,
        kind: ClipboardShortcutKind,
        binding: HotkeyBinding,
    ) -> Result<(), String> {
        let other = match kind {
            ClipboardShortcutKind::History => ClipboardShortcutKind::Sequential,
            ClipboardShortcutKind::Sequential => ClipboardShortcutKind::History,
        };
        if self.local.clipboard_hotkeys.slot(other).binding == binding {
            return Err(format!(
                "{} is already assigned to {}.",
                binding.display(ansa_platform_api::host_lifecycle::HostBackend::current()),
                other.label().to_lowercase()
            ));
        }
        if self
            .summon_binding()
            .is_some_and(|summon| summon == binding)
        {
            return Err(format!(
                "{} is already used by the launcher shortcut.",
                binding.display(ansa_platform_api::host_lifecycle::HostBackend::current())
            ));
        }
        let Some(registration) = self
            .local
            .clipboard_hotkeys
            .slot(kind)
            .registration
            .as_ref()
        else {
            return Err("Global shortcut registration is unavailable.".to_owned());
        };
        registration
            .probe_binding(binding)
            .map_err(|error| error.to_string())
    }

    /// Apply a clipboard shortcut at runtime and persist it.
    ///
    /// Uses `HotkeyRegistration::rebind`: the replacement is registered first,
    /// the setting is saved, then the old native registration is released. A
    /// conflict or save failure leaves the old shortcut intact and returns a
    /// user-facing error to the settings editor.
    pub(crate) fn apply_clipboard_shortcut(
        &mut self,
        kind: ClipboardShortcutKind,
        binding: HotkeyBinding,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let key = kind.setting_key();
        let revision = self
            .driver
            .as_ref()
            .ok_or_else(|| "Clipboard settings storage is unavailable.".to_owned())?
            .get_setting(key)
            .ok()
            .flatten()
            .and_then(|snapshot| snapshot.revision);
        let driver = self
            .driver
            .as_ref()
            .ok_or_else(|| "Clipboard settings storage is unavailable.".to_owned())?;
        let slot = self.local.clipboard_hotkeys.slot_mut(kind);
        let registration = slot
            .registration
            .as_mut()
            .ok_or_else(|| "Global shortcut registration is unavailable.".to_owned())?;
        registration
            .rebind(binding, |chord| {
                driver
                    .set_setting(key, &SettingValue::Hotkey(chord.canonical()), revision)
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })
            .map_err(|error| error.to_string())?;
        let canonical = binding.canonical();
        slot.binding = binding;
        slot.error = None;
        match kind {
            ClipboardShortcutKind::History => {
                self.local.clipboard_settings.history_shortcut = canonical;
            }
            ClipboardShortcutKind::Sequential => {
                self.local.clipboard_settings.sequential_shortcut = canonical;
            }
        }
        cx.notify();
        Ok(())
    }

    /// Handle one accepted global clipboard shortcut event on the UI thread.
    pub(crate) fn handle_clipboard_hotkey(
        &mut self,
        kind: ClipboardShortcutKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing(cx) || self.local.clipboard_edit.is_some() {
            return;
        }
        match kind {
            ClipboardShortcutKind::History => {
                self.local.clipboard_menu = None;
                self.local.clipboard_type_open = false;
                self.local.clipboard_confirm = None;
                // `visible` alone does not prove the launcher owns focus: a
                // fresh process can report visible while another app is
                // foreground, and the user may have switched away without a
                // dismissal. In both cases the current foreground window is
                // the destination and must be captured again.
                #[cfg(windows)]
                let needs_summon = !self.visible
                    || !self
                        .native_handle
                        .is_some_and(ansa_platform_windows::launcher_is_foreground);
                #[cfg(not(windows))]
                let needs_summon = !self.visible;
                if needs_summon {
                    #[cfg(windows)]
                    {
                        let target =
                            ansa_platform_windows::capture_foreground_target(self.native_handle);
                        self.summon_or_dismiss(target, window, cx);
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = crate::native_host::request_focus(self, window, cx);
                        if !self.visible {
                            return;
                        }
                    }
                } else {
                    window.activate_window();
                }
                if self.visible {
                    self.ensure_local_services();
                    self.switch_scope(QuickScope::Clipboard, window, cx);
                    self.focus_feature_search(window, cx);
                    let query = self.feature_query();
                    self.refresh_clipboard_rows(&query, cx);
                    cx.notify();
                }
            }
            ClipboardShortcutKind::Sequential => {
                // Retain the target captured at summon time only while the
                // launcher is actually foreground. If it is hidden or merely
                // visible behind another app, capture the current foreground
                // destination instead of pasting into a stale target.
                #[cfg(windows)]
                let capture_target = !self.visible
                    || !self
                        .native_handle
                        .is_some_and(ansa_platform_windows::launcher_is_foreground);
                #[cfg(not(windows))]
                let capture_target = !self.visible;
                if capture_target {
                    #[cfg(windows)]
                    {
                        if let Some(target) =
                            ansa_platform_windows::capture_foreground_target(self.native_handle)
                        {
                            self.local.invocation = self.local.invocation.wrapping_add(1);
                            self.local.foreground_app =
                                ansa_platform_api::foreground::foreground_application();
                            self.local.insertion_target =
                                Some(ansa_platform_windows::insertion_target_from_focus(
                                    &target,
                                    self.local.invocation,
                                ));
                        }
                    }
                    #[cfg(not(windows))]
                    {
                        self.local.foreground_app =
                            ansa_platform_api::foreground::foreground_application();
                        self.local.insertion_target =
                            ansa_platform_api::insertion::capture_insertion_target(
                                None,
                                unix_now(),
                            );
                    }
                }
                self.ensure_local_services();
                let next = self
                    .local
                    .clipboard
                    .as_mut()
                    .and_then(|service| service.sequential_next(unix_now()));
                if let Some(id) = next {
                    self.clipboard_paste_action(id, false, window, cx);
                } else {
                    self.status = "No clipboard entries to paste sequentially".to_owned();
                    cx.notify();
                }
            }
        }
    }

    /// Release clipboard shortcuts explicitly (used before coordinated exit).
    pub(crate) fn suspend_clipboard_hotkeys(&mut self) {
        self.local.clipboard_hotkeys.suspend_all();
    }
}

trait SettingValueShortcutExt {
    fn shortcut_binding(self) -> Option<HotkeyBinding>;
}

impl SettingValueShortcutExt for SettingValue {
    fn shortcut_binding(self) -> Option<HotkeyBinding> {
        match self {
            SettingValue::Hotkey(text) => HotkeyBinding::parse(&text).ok(),
            _ => None,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_kinds_map_to_persisted_keys_and_defaults() {
        assert_eq!(
            ClipboardShortcutKind::History.setting_key(),
            SettingKey::ClipboardHistoryShortcut
        );
        assert_eq!(
            ClipboardShortcutKind::Sequential.setting_key(),
            SettingKey::ClipboardSequentialShortcut
        );
        let history = HotkeyBinding::parse("Ctrl+Shift+V").unwrap();
        let sequential = HotkeyBinding::parse("Ctrl+Shift+Alt+V").unwrap();
        assert_ne!(history, sequential);
    }

    #[test]
    fn uninitialized_or_suspended_slots_report_clear_status() {
        let hotkeys = ClipboardHotkeys::default();
        assert!(hotkeys.error(ClipboardShortcutKind::History).is_some());
        let mut hotkeys = ClipboardHotkeys::default();
        let binding = HotkeyBinding::parse("Ctrl+Shift+V").unwrap();
        let sender = hotkeys.sender.clone();
        hotkeys.history.registration = Some(HotkeyRegistration::suspended(binding, move |event| {
            let _ = sender.try_send((ClipboardShortcutKind::History, Instant::now(), event));
        }));
        hotkeys.history.error = Some("conflict".to_owned());
        assert_eq!(
            hotkeys.error(ClipboardShortcutKind::History).as_deref(),
            Some("conflict")
        );
        hotkeys.suspend_all();
    }
}
