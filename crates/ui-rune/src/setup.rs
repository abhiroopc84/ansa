//! First-run setup card wired to the real onboarding model and host probes.

use ansa_onboarding::{
    LaunchOutcome as OnboardingLaunchOutcome, Onboarding, ProbeOutcome, Shortcut, ShortcutProbe,
    Step,
};
use rune::{Key, KeyEvent, Tx};

use crate::Launcher;
use crate::daily::{self, RecordedKeystroke, RecordedModifiers, SetupControl, SetupSession};
use crate::hotkeys::ShortcutKind;

pub(crate) struct SetupState {
    pub(crate) session: SetupSession,
}

impl std::fmt::Debug for SetupState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SetupState")
            .field("step", &self.session.onboarding().step())
            .field("recording", &self.session.recording)
            .finish()
    }
}

impl SetupState {
    pub(crate) fn new(onboarding: Onboarding) -> Self {
        Self {
            session: SetupSession::new(onboarding),
        }
    }
}

struct Probe {
    outcome: ProbeOutcome,
}

impl ShortcutProbe for Probe {
    fn probe(&self, _shortcut: &Shortcut) -> ProbeOutcome {
        self.outcome.clone()
    }
}

impl Launcher {
    pub(crate) fn setup_shortcut_recording(&self) -> bool {
        self.setup
            .as_ref()
            .is_some_and(|setup| setup.session.recording)
    }

    fn setup_probe_for(&self, shortcut: &Shortcut) -> ProbeOutcome {
        let Ok(binding) = ansa_platform_api::hotkey::HotkeyBinding::parse(&shortcut.display())
        else {
            return ProbeOutcome::Denied {
                reason: "The shortcut format is not supported.".to_owned(),
            };
        };
        match self.hotkeys.probe(ShortcutKind::Summon, binding) {
            Ok(()) => ProbeOutcome::Available,
            Err(error) if error.contains("already assigned") || error.contains("already used") => {
                ProbeOutcome::Conflict { source: error }
            }
            Err(error) if error.contains("Unsupported") || error.contains("unavailable") => {
                ProbeOutcome::Unsupported
            }
            Err(error) => ProbeOutcome::Denied { reason: error },
        }
    }

    pub(crate) fn setup_continue(&mut self, tx: &mut Tx) {
        let Some(mut setup) = self.setup.take() else {
            return;
        };
        let step = setup.session.onboarding().step();
        let candidate = setup.session.candidate;
        let outcome = self.setup_probe_for(&candidate);
        let probe = Probe { outcome };
        setup.session.continue_setup(&probe);
        if setup.session.message().is_none()
            && step == Step::Shortcut
            && let Ok(binding) =
                ansa_platform_api::hotkey::HotkeyBinding::parse(&candidate.display())
        {
            let handle = self.driver.as_ref().map(|driver| {
                let revision = driver
                    .get_setting(ansa_storage::SettingKey::Hotkey)
                    .ok()
                    .flatten()
                    .and_then(|snapshot| snapshot.revision);
                (revision, driver)
            });
            let result = self.hotkeys.rebind(ShortcutKind::Summon, binding, |chord| {
                let driver = handle
                    .as_ref()
                    .map(|(_, driver)| *driver)
                    .ok_or_else(|| "Storage is unavailable".to_owned())?;
                driver
                    .set_setting(
                        ansa_storage::SettingKey::Hotkey,
                        &ansa_storage::SettingValue::Hotkey(chord.canonical()),
                        handle.as_ref().and_then(|(revision, _)| *revision),
                    )
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            });
            if let Err(error) = result {
                setup.session.set_message(error);
            }
        }
        self.setup = Some(setup);
        self.sync_window_height(tx);
    }

    pub(crate) fn setup_activate(&mut self, control: SetupControl, tx: &mut Tx) {
        match control {
            SetupControl::Continue | SetupControl::Finish => self.setup_continue(tx),
            SetupControl::RecordShortcut => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.recording = true;
                    setup
                        .session
                        .set_message("Press your shortcut, then Enter to confirm.");
                }
            }
            SetupControl::Preset(shortcut) => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.candidate = shortcut;
                    setup.session.recording = false;
                }
            }
            SetupControl::TestLaunch => self.setup_test_launch(),
            SetupControl::Skip => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.skip();
                }
                self.sync_window_height(tx);
            }
            SetupControl::Reset => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.reset();
                }
            }
            SetupControl::Close => self.setup_close(tx),
        }
    }

    pub(crate) fn setup_focus_next(&mut self, forward: bool) {
        if let Some(setup) = self.setup.as_mut() {
            setup.session.focus_next(forward);
        }
    }

    pub(crate) fn setup_activated_focused(&mut self, tx: &mut Tx) {
        let control = self
            .setup
            .as_ref()
            .and_then(|setup| setup.session.focused());
        if let Some(control) = control {
            self.setup_activate(control, tx);
        }
    }

    pub(crate) fn setup_close(&mut self, tx: &mut Tx) {
        let Some(setup) = self.setup.as_ref() else {
            return;
        };
        if setup.session.onboarding().status().is_completed() {
            self.setup = None;
            self.sync_window_height(tx);
            return;
        }
        // Closing the first-run card keeps built-ins usable; setup can be
        // reopened from the Start Setup command.
        self.setup = None;
        self.sync_window_height(tx);
    }

    pub(crate) fn setup_back(&mut self, tx: &mut Tx) -> bool {
        let Some(setup) = self.setup.as_mut() else {
            return false;
        };
        let keep = setup.session.back();
        if !keep {
            self.setup = None;
            self.sync_window_height(tx);
        }
        true
    }

    pub(crate) fn setup_record_key(&mut self, ev: &KeyEvent) -> bool {
        let Some(setup) = self.setup.as_mut() else {
            return false;
        };
        if !setup.session.recording {
            return false;
        }
        if ev.key == Key::Escape {
            setup.session.back();
            return true;
        }
        if ev.key == Key::Enter {
            setup.session.recording = false;
            return true;
        }
        let mut parts = Vec::new();
        if ev.mods.ctrl || ev.mods.cmd && !cfg!(target_os = "macos") {
            parts.push("Ctrl");
        }
        if ev.mods.alt {
            parts.push("Alt");
        }
        if ev.mods.shift {
            parts.push("Shift");
        }
        if ev.mods.logo || (ev.mods.cmd && cfg!(target_os = "macos")) {
            parts.push("Super");
        }
        let key = match &ev.key {
            Key::Text(text) if text.len() == 1 => text.to_ascii_uppercase(),
            Key::Command(ch) => ch.to_ascii_uppercase().to_string(),
            Key::Function(n) => format!("F{n}"),
            Key::Enter => "Enter".to_owned(),
            Key::Tab => "Tab".to_owned(),
            Key::Backspace => "Backspace".to_owned(),
            Key::Delete => "Delete".to_owned(),
            Key::Insert => "Insert".to_owned(),
            Key::Home => "Home".to_owned(),
            Key::End => "End".to_owned(),
            Key::PageUp => "PageUp".to_owned(),
            Key::PageDown => "PageDown".to_owned(),
            Key::Up => "Up".to_owned(),
            Key::Down => "Down".to_owned(),
            Key::Left => "Left".to_owned(),
            Key::Right => "Right".to_owned(),
            Key::Escape => return true,
            Key::Modifier { .. } => {
                setup.session.record_unusable();
                return true;
            }
            _ => {
                setup.session.record_unusable();
                return true;
            }
        };
        parts.push(&key);
        let chord = parts.join("+");
        setup.session.record(&RecordedKeystroke {
            key,
            modifiers: RecordedModifiers {
                control: ev.mods.ctrl || (ev.mods.cmd && !cfg!(target_os = "macos")),
                alt: ev.mods.alt,
                shift: ev.mods.shift,
                platform: ev.mods.logo || (ev.mods.cmd && cfg!(target_os = "macos")),
            },
        });
        let _ = chord;
        true
    }

    pub(crate) fn setup_test_launch(&mut self) {
        let Some(setup) = self.setup.as_mut() else {
            return;
        };
        let Some((id, title)) = daily::find_launch_target(self.engine.catalog(), None) else {
            setup
                .session
                .set_message("No launchable application is available to try yet.");
            return;
        };
        let entry = self
            .native_entries
            .iter()
            .find(|entry| entry.id == id.as_str())
            .cloned();
        let outcome = match entry {
            Some(entry) => {
                let outcome = ansa_platform_api::launch_or_switch_selected(&entry);
                let (mapped, _) = daily::map_launch_outcome(outcome);
                mapped
            }
            None => OnboardingLaunchOutcome::Failed {
                reason: "The application entry is no longer present.".to_owned(),
            },
        };
        let probe = daily::FixedLaunchProbe::new(outcome);
        setup.session.test_launch(&title, id, &probe);
    }
}

pub(crate) fn step_title(step: Step) -> &'static str {
    match step {
        Step::Welcome => "Welcome to ansa",
        Step::Shortcut => "Pick your shortcut",
        Step::TryLaunch => "Try a launch",
        Step::Integrations | Step::Done => "You're set",
    }
}

pub(crate) fn step_body(step: Step) -> &'static str {
    match step {
        Step::Welcome => "One shortcut to your everyday. Setup only takes a moment.",
        Step::Shortcut => "Choose how ansa appears from anywhere on your desktop.",
        Step::TryLaunch => "Launch an app and verify that ansa works on this machine.",
        Step::Integrations => "Optional integrations can be configured later in Settings.",
        Step::Done => "Setup complete. Press Ctrl+, at any time to reopen Settings.",
    }
}
