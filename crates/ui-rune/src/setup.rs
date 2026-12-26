//! First-run setup card wired to the real onboarding model and host probes.

use std::time::Duration;

use ansa_onboarding::{
    LaunchOutcome as OnboardingLaunchOutcome, Onboarding, ProbeOutcome, Shortcut, ShortcutProbe,
    Step,
};
use ansa_platform_api::hotkey::HotkeyBinding;
use ansa_storage::{SettingKey, SettingValue};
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

    /// Keeps the candidate aligned with the shortcut that is actually
    /// registered, so continuing setup does not silently replace a saved
    /// custom shortcut with the documented default.
    pub(crate) fn sync_candidate(&mut self, label: &str) {
        if let Ok(shortcut) = Shortcut::parse(label) {
            self.session.candidate = shortcut;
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
        let Ok(binding) = HotkeyBinding::parse(&shortcut.display()) else {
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

    fn apply_setup_shortcut(&mut self, candidate: Shortcut) -> Result<(), String> {
        let binding =
            HotkeyBinding::parse(&candidate.display()).map_err(|error| error.to_string())?;
        let current = self.hotkeys.binding(ShortcutKind::Summon);
        if self.hotkeys.primary_registered() && current == Some(binding) {
            return Ok(());
        }
        let revision = self.driver.as_ref().and_then(|driver| {
            driver
                .get_setting(SettingKey::Hotkey)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision)
        });
        let save_result = {
            let driver = self.driver.as_ref();
            self.hotkeys.rebind(ShortcutKind::Summon, binding, |chord| {
                let driver = driver.ok_or_else(|| "Storage is busy. Try again.".to_owned())?;
                driver
                    .set_setting(
                        SettingKey::Hotkey,
                        &SettingValue::Hotkey(chord.canonical()),
                        revision,
                    )
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })
        };
        save_result?;
        if let Some(settings) = self.persisted_settings.as_mut() {
            settings.hotkey = binding.canonical();
        }
        Ok(())
    }

    pub(crate) fn setup_continue(&mut self, tx: &mut Tx) {
        let Some(mut setup) = self.setup.take() else {
            return;
        };
        setup.session.stop_recording();
        crate::recorder::stop();
        let step = setup.session.onboarding().step();
        let completed = setup.session.onboarding().status().is_completed();
        let candidate = setup.session.candidate;
        if (step == Step::Shortcut || (completed && step == Step::Done))
            && let Err(error) = self.apply_setup_shortcut(candidate)
        {
            setup.session.set_message(error);
            setup.session.focus_control(SetupControl::RecordShortcut);
            self.setup = Some(setup);
            self.sync_window_height(tx);
            return;
        }
        let outcome = self.setup_probe_for(&candidate);
        let probe = Probe { outcome };
        setup.session.continue_setup(&probe);
        if setup.session.message().is_none() && setup.session.onboarding().status().is_completed() {
            self.setup = None;
            crate::recorder::stop();
            self.query = rune::TextEdit::new("");
            self.feature_edit = rune::TextEdit::new("");
            self.query.focused = true;
            self.engine.set_query("");
            self.status = "Setup complete".to_owned();
            self.sync_window_height(tx);
            tx.focus("search", false);
            return;
        }
        if let Some(message) = setup.session.message().map(str::to_owned) {
            self.status = message;
        }
        self.setup = Some(setup);
        self.sync_window_height(tx);
    }

    pub(crate) fn setup_activate(&mut self, control: SetupControl, tx: &mut Tx) {
        match control {
            SetupControl::Continue | SetupControl::Finish => self.setup_continue(tx),
            SetupControl::RecordShortcut => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.begin_recording();
                }
                if let Err(error) = crate::recorder::start(false) {
                    if let Some(setup) = self.setup.as_mut() {
                        setup.session.stop_recording();
                        setup.session.set_message(error);
                    }
                } else {
                    tx.wake_after(Duration::from_millis(16));
                }
            }
            SetupControl::Preset(shortcut) => {
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.candidate = shortcut;
                    setup.session.stop_recording();
                    setup.session.focus_control(SetupControl::Continue);
                }
                crate::recorder::stop();
                self.setup_continue(tx);
            }
            SetupControl::TestLaunch => self.setup_test_launch(tx),
            SetupControl::Skip => {
                crate::recorder::stop();
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.stop_recording();
                    setup.session.skip();
                }
                self.sync_window_height(tx);
            }
            SetupControl::Reset => {
                crate::recorder::stop();
                if let Some(setup) = self.setup.as_mut() {
                    setup.session.stop_recording();
                    setup.session.reset();
                }
                self.sync_window_height(tx);
            }
            SetupControl::Close => {
                let keep = self
                    .setup
                    .as_mut()
                    .is_some_and(|setup| setup.session.back());
                if keep {
                    crate::recorder::stop();
                    if let Some(setup) = self.setup.as_ref()
                        && let Some(message) = setup.session.message().map(str::to_owned)
                    {
                        self.status = message;
                    }
                    self.sync_window_height(tx);
                } else {
                    self.setup_close(tx);
                }
            }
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
        crate::recorder::stop();
        if self.setup.is_none() {
            return;
        }
        self.setup = None;
        self.query = rune::TextEdit::new("");
        self.feature_edit = rune::TextEdit::new("");
        self.query.focused = true;
        self.engine.set_query("");
        self.sync_window_height(tx);
        tx.focus("search", false);
    }

    pub(crate) fn setup_back(&mut self, tx: &mut Tx) -> bool {
        let Some(setup) = self.setup.as_mut() else {
            return false;
        };
        let keep = setup.session.back();
        if !keep {
            crate::recorder::stop();
            self.setup = None;
            self.query = rune::TextEdit::new("");
            self.feature_edit = rune::TextEdit::new("");
            self.query.focused = true;
            self.engine.set_query("");
            self.sync_window_height(tx);
            tx.focus("search", false);
        } else {
            crate::recorder::stop();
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
            crate::recorder::stop();
            return true;
        }
        if ev.key == Key::Enter {
            setup.session.stop_recording();
            crate::recorder::stop();
            return true;
        }
        let key = match &ev.key {
            Key::Text(text) if text == " " => "Space".to_owned(),
            Key::Text(text) if text.chars().count() == 1 => text.to_ascii_uppercase(),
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
        let mac = cfg!(target_os = "macos");
        let modifiers = RecordedModifiers {
            control: ev.mods.ctrl || (ev.mods.cmd && !mac),
            alt: ev.mods.alt,
            shift: ev.mods.shift,
            platform: ev.mods.logo || (ev.mods.cmd && mac),
        };
        if !(modifiers.control || modifiers.alt || modifiers.shift || modifiers.platform) {
            setup.session.record_unusable();
            return true;
        }
        setup.session.record(&RecordedKeystroke { key, modifiers });
        if !setup.session.recording {
            crate::recorder::stop();
        }
        true
    }

    /// Drains the Windows keyboard camera while onboarding is recording.
    pub(crate) fn poll_setup_recorder(&mut self) -> bool {
        let Some(setup) = self.setup.as_mut() else {
            crate::recorder::stop();
            return false;
        };
        if !setup.session.recording {
            crate::recorder::stop();
            return false;
        }
        let mut changed = false;
        for (event, chord) in crate::recorder::take() {
            changed = true;
            match event {
                crate::recorder::Recorded::Escape => {
                    setup.session.back();
                }
                crate::recorder::Recorded::Chord => {
                    if let Some(chord) = chord {
                        setup.session.record_text(&chord);
                    }
                }
                crate::recorder::Recorded::Confirm | crate::recorder::Recorded::Unusable => {
                    setup.session.record_unusable();
                }
                crate::recorder::Recorded::Modifiers(_) => {}
            }
            if !setup.session.recording {
                break;
            }
        }
        if !setup.session.recording {
            crate::recorder::stop();
        }
        changed
    }

    /// Treats a press of the already-registered summon shortcut as a capture
    /// while setup is listening, instead of dismissing the launcher.
    pub(crate) fn setup_capture_active_shortcut(&mut self) -> bool {
        if !self
            .setup
            .as_ref()
            .is_some_and(|setup| setup.session.recording)
        {
            return false;
        }
        let label = self.hotkeys.label(ShortcutKind::Summon);
        let Ok(shortcut) = Shortcut::parse(&label) else {
            return false;
        };
        let Some(setup) = self.setup.as_mut() else {
            return false;
        };
        setup.session.candidate = shortcut;
        setup.session.stop_recording();
        setup
            .session
            .set_message(format!("Using current shortcut {}.", shortcut.display()));
        setup.session.focus_control(SetupControl::Continue);
        crate::recorder::stop();
        true
    }

    pub(crate) fn setup_test_launch(&mut self, tx: &mut Tx) {
        let Some(setup) = self.setup.as_mut() else {
            return;
        };
        let preferred = self.engine.selected_id().cloned();
        let Some((id, title)) =
            daily::find_launch_target(self.engine.catalog(), preferred.as_ref())
        else {
            setup
                .session
                .set_message("No application is available to try yet.");
            self.sync_window_height(tx);
            return;
        };
        let entry = self
            .native_entries
            .iter()
            .find(|entry| entry.id == id.as_str())
            .cloned();
        setup.session.set_message(format!("Testing {title}…"));
        let handle = self.handle.clone();
        let title_for_task = title.clone();
        let id_for_task = id.clone();
        std::thread::spawn(move || {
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
            handle.update(move |s, tx| {
                let Some(setup) = s.setup.as_mut() else {
                    return;
                };
                if setup.session.onboarding().step() != Step::TryLaunch {
                    return;
                }
                let probe = daily::FixedLaunchProbe::new(outcome);
                setup
                    .session
                    .test_launch(&title_for_task, id_for_task, &probe);
                if let Some(message) = setup.session.message().map(str::to_owned) {
                    s.status = message;
                }
                s.sync_window_height(tx);
            });
        });
        self.sync_window_height(tx);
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
