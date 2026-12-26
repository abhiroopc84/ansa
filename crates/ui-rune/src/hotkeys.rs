//! Global shortcut registration for the launcher and clipboard actions.
//!
//! Registration goes through `ansa-platform-api` (Win32 RegisterHotKey on
//! Windows, Carbon on macOS, X11 passive grabs on Linux), keeping the
//! side-aware shortcut grammar and transactional rebinding. Native callbacks
//! only enqueue an intent; `poll` drains it on the UI thread.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ansa_platform_api::host_lifecycle::HostBackend;
use ansa_platform_api::hotkey::{HotkeyBinding, HotkeyEvent, HotkeyRegistration};
use ansa_storage::{SettingKey, SettingValue};

/// Which global shortcut fired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutKind {
    Summon,
    ClipboardHistory,
    ClipboardSequential,
}

impl ShortcutKind {
    pub(crate) fn setting_key(self) -> Option<SettingKey> {
        match self {
            Self::Summon => Some(SettingKey::Hotkey),
            Self::ClipboardHistory => Some(SettingKey::ClipboardHistoryShortcut),
            Self::ClipboardSequential => Some(SettingKey::ClipboardSequentialShortcut),
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Summon => "launcher",
            Self::ClipboardHistory => "clipboard history",
            Self::ClipboardSequential => "sequential paste",
        }
    }
}

struct Queued {
    kind: ShortcutKind,
    at: Instant,
    event: HotkeyEvent,
}

#[derive(Clone, Default)]
pub(crate) struct HotkeyQueue {
    inner: Arc<Mutex<VecDeque<Queued>>>,
}

impl HotkeyQueue {
    pub(crate) fn push(&self, kind: ShortcutKind, event: HotkeyEvent) {
        if let Ok(mut queue) = self.inner.lock() {
            if queue.len() >= 32 {
                queue.pop_front();
            }
            queue.push_back(Queued {
                kind,
                at: Instant::now(),
                event,
            });
        }
    }

    pub(crate) fn drain(&self) -> Vec<(ShortcutKind, Instant, HotkeyEvent)> {
        let mut out = Vec::new();
        if let Ok(mut queue) = self.inner.lock() {
            while let Some(item) = queue.pop_front() {
                out.push((item.kind, item.at, item.event));
            }
        }
        out
    }
}

#[derive(Default)]
pub(crate) struct Hotkeys {
    pub(crate) queue: HotkeyQueue,
    pub(crate) primary: Option<HotkeyRegistration>,
    pub(crate) history: Option<HotkeyRegistration>,
    pub(crate) sequential: Option<HotkeyRegistration>,
    notice: Option<String>,
    pub(crate) history_error: Option<String>,
    pub(crate) sequential_error: Option<String>,
    pub(crate) win_tap: bool,
}

impl std::fmt::Debug for Hotkeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hotkeys")
            .field("primary", &self.primary.is_some())
            .field("history", &self.history.is_some())
            .field("sequential", &self.sequential.is_some())
            .field("win_tap", &self.win_tap)
            .finish()
    }
}

impl Hotkeys {
    pub(crate) fn notice(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    fn registration(&self, kind: ShortcutKind) -> Option<&HotkeyRegistration> {
        match kind {
            ShortcutKind::Summon => self.primary.as_ref(),
            ShortcutKind::ClipboardHistory => self.history.as_ref(),
            ShortcutKind::ClipboardSequential => self.sequential.as_ref(),
        }
    }

    pub(crate) fn accepts(&self, kind: ShortcutKind, event: HotkeyEvent) -> bool {
        self.registration(kind)
            .is_some_and(|registration| registration.accepts(event))
    }

    pub(crate) fn binding(&self, kind: ShortcutKind) -> Option<HotkeyBinding> {
        self.registration(kind).map(HotkeyRegistration::binding)
    }

    pub(crate) fn label(&self, kind: ShortcutKind) -> String {
        self.binding(kind)
            .unwrap_or(HotkeyBinding::DEFAULT)
            .display(HostBackend::current())
    }

    pub(crate) fn primary_registered(&self) -> bool {
        self.primary.as_ref().is_some_and(|registration| {
            registration.status() == ansa_platform_api::hotkey::HotkeyStatus::Registered
        })
    }

    pub(crate) fn install(
        &mut self,
        saved_primary: Option<&str>,
        wake: impl Fn() + Send + Sync + 'static,
    ) {
        let queue = self.queue.clone();
        let wake = Arc::new(wake);
        let callback = move |kind: ShortcutKind| {
            let queue = queue.clone();
            let wake = wake.clone();
            move |event: HotkeyEvent| {
                queue.push(kind, event);
                wake();
            }
        };
        let primary_cb = callback(ShortcutKind::Summon);
        match HotkeyRegistration::register_saved(saved_primary, primary_cb) {
            Ok((registration, warning)) => {
                if let Some(warning) = warning {
                    self.notice = Some(warning.to_string());
                }
                let binding = registration.binding();
                if registration.status() != ansa_platform_api::hotkey::HotkeyStatus::Registered {
                    self.notice = Some(format!(
                        "Launcher shortcut {} is unavailable: {}",
                        binding.display(HostBackend::current()),
                        match registration.status() {
                            ansa_platform_api::hotkey::HotkeyStatus::Degraded(reason)
                            | ansa_platform_api::hotkey::HotkeyStatus::Unsupported(reason) =>
                                reason.to_owned(),
                            _ => "suspended".to_owned(),
                        }
                    ));
                }
                self.primary = Some(registration);
            }
            Err(error) => {
                self.notice = Some(error.to_string());
                // Keep the route available for rebinding even if the saved
                // shortcut couldn't be acquired during startup.
                let binding = saved_primary
                    .and_then(|saved| HotkeyBinding::parse(saved).ok())
                    .unwrap_or(HotkeyBinding::DEFAULT);
                self.primary = Some(HotkeyRegistration::suspended(
                    binding,
                    callback(ShortcutKind::Summon),
                ));
            }
        }
        for (kind, raw) in [
            (
                ShortcutKind::ClipboardHistory,
                SettingKey::ClipboardHistoryShortcut.default_value(),
            ),
            (
                ShortcutKind::ClipboardSequential,
                SettingKey::ClipboardSequentialShortcut.default_value(),
            ),
        ] {
            let text = match raw {
                SettingValue::Hotkey(text) => Some(text),
                _ => None,
            };
            let (binding, parse_error) = match text.as_deref().map(HotkeyBinding::parse) {
                Some(Ok(binding)) => (binding, None),
                Some(Err(error)) => (
                    HotkeyBinding::parse("Ctrl+Shift+V").unwrap_or(HotkeyBinding::DEFAULT),
                    Some(error.to_string()),
                ),
                None => (
                    HotkeyBinding::parse("Ctrl+Shift+V").unwrap_or(HotkeyBinding::DEFAULT),
                    None,
                ),
            };
            let mut registration = HotkeyRegistration::suspended(binding, callback(kind));
            let resume_error = if parse_error.is_none() {
                registration.resume().err().map(|error| error.to_string())
            } else {
                None
            };
            let error = parse_error.or(resume_error);
            match kind {
                ShortcutKind::ClipboardHistory => {
                    self.history_error = error;
                    self.history = Some(registration);
                }
                ShortcutKind::ClipboardSequential => {
                    self.sequential_error = error;
                    self.sequential = Some(registration);
                }
                _ => {}
            }
        }
    }

    fn check_conflicts(&self, kind: ShortcutKind, binding: HotkeyBinding) -> Result<(), String> {
        for other in [
            ShortcutKind::Summon,
            ShortcutKind::ClipboardHistory,
            ShortcutKind::ClipboardSequential,
        ] {
            if other == kind {
                continue;
            }
            if self.binding(other) == Some(binding) {
                return Err(format!(
                    "{} is already assigned to {}.",
                    binding.display(HostBackend::current()),
                    other.label()
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn probe(&self, kind: ShortcutKind, binding: HotkeyBinding) -> Result<(), String> {
        self.check_conflicts(kind, binding)?;
        let registration = self
            .registration(kind)
            .ok_or_else(|| "Global shortcut registration is unavailable.".to_owned())?;
        registration
            .probe_binding(binding)
            .map_err(|error| error.to_string())
    }

    pub(crate) fn rebind(
        &mut self,
        kind: ShortcutKind,
        binding: HotkeyBinding,
        save: impl FnOnce(HotkeyBinding) -> Result<(), String>,
    ) -> Result<(), String> {
        self.check_conflicts(kind, binding)?;
        let registration = match kind {
            ShortcutKind::Summon => self.primary.as_mut(),
            ShortcutKind::ClipboardHistory => self.history.as_mut(),
            ShortcutKind::ClipboardSequential => self.sequential.as_mut(),
        }
        .ok_or_else(|| "Global shortcut registration is unavailable.".to_owned())?;
        registration
            .rebind(binding, save)
            .map_err(|error| error.to_string())?;
        match kind {
            ShortcutKind::Summon => {
                self.notice = None;
            }
            ShortcutKind::ClipboardHistory => {
                self.history_error = None;
            }
            ShortcutKind::ClipboardSequential => {
                self.sequential_error = None;
            }
        }
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn startup_conflict_keeps_launcher_shortcut_editable() {
        let saved = "Ctrl+Alt+Shift+F23";
        let binding = HotkeyBinding::parse(saved).unwrap();
        let reservation = HotkeyRegistration::register_binding(binding, |_| {}).unwrap();
        let mut hotkeys = Hotkeys::default();
        hotkeys.install(Some(saved), || {});
        assert!(!hotkeys.primary_registered());
        assert_eq!(hotkeys.binding(ShortcutKind::Summon), Some(binding));

        drop(reservation);
        hotkeys
            .rebind(ShortcutKind::Summon, binding, |confirmed| {
                assert_eq!(confirmed, binding);
                Ok(())
            })
            .unwrap();
        assert!(hotkeys.primary_registered());
    }
}
