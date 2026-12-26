//! Settings window state, hotkey recorder and preference actions.

use std::time::Duration;

use ansa_platform_api::hotkey::{HotkeyBinding, HotkeyStatus};
use ansa_storage::{SettingKey, SettingValue};
use rune::{Key, KeyEvent, SharedWindowSpec, Titlebar, Tx, WindowOptions};

use crate::Launcher;
use crate::home::PreferenceControl;
use crate::hotkeys::ShortcutKind;
use crate::views::settings::settings_view;

pub(crate) const EXTENSIONS_SECTION_INDEX: usize = 9;

pub(crate) const SETTINGS_SECTIONS: [(&str, &str); 10] = [
    ("General", "general"),
    ("Clipboard", "clipboard"),
    ("Appearance", "appearance"),
    ("Home", "home"),
    ("Behavior", "behavior"),
    ("Integration", "integration"),
    ("AI", "ai"),
    ("Quick Actions", "quick-actions"),
    ("Maintenance", "maintenance"),
    ("Extensions", "extensions"),
];

pub(crate) const SETTINGS_WINDOW_WIDTH: f32 = 920.0;
pub(crate) const SETTINGS_WINDOW_HEIGHT: f32 = 620.0;
pub(crate) const SETTINGS_MIN_WIDTH: f32 = 900.0;
pub(crate) const SETTINGS_MIN_HEIGHT: f32 = 440.0;
pub(crate) const SETTINGS_TITLEBAR_HEIGHT: f32 = 40.0;
/// Raycast-style top tab strip height. Tabs replace the old left sidebar so the
/// window reads the same on every platform.
pub(crate) const SETTINGS_TABS_HEIGHT: f32 = 64.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SettingsSummary {
    pub(crate) applications: String,
    pub(crate) summon: String,
    pub(crate) appearance: String,
    pub(crate) vault: String,
    pub(crate) storage: String,
}

#[derive(Debug)]
pub(crate) struct HotkeyEditor {
    pub(crate) target: ShortcutKind,
    pub(crate) recording: bool,
    pub(crate) message: Option<String>,
    pub(crate) modifier_preview: u8,
    modifiers_captured: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(crate) enum DeeplinkHandlerState {
    #[default]
    Checking,
    Registered,
    NotRegistered,
    Other(String),
    Unsupported,
    Error(String),
}

#[derive(Clone, Debug)]
pub(crate) struct DeeplinkSettingsState {
    pub(crate) state: DeeplinkHandlerState,
    pub(crate) checking: bool,
    pub(crate) busy: bool,
    pub(crate) notice: Option<String>,
    pub(crate) error: Option<String>,
}

impl Default for DeeplinkSettingsState {
    fn default() -> Self {
        Self {
            state: DeeplinkHandlerState::Checking,
            checking: false,
            busy: false,
            notice: None,
            error: None,
        }
    }
}

impl DeeplinkSettingsState {
    pub(crate) fn status_label(&self) -> String {
        if self.busy {
            return "Registering…".to_owned();
        }
        if self.checking {
            return "Checking…".to_owned();
        }
        match &self.state {
            DeeplinkHandlerState::Checking => "Checking…".to_owned(),
            DeeplinkHandlerState::Registered => "Registered".to_owned(),
            DeeplinkHandlerState::NotRegistered => "Not registered".to_owned(),
            DeeplinkHandlerState::Other(name) => format!("Handled by {name}"),
            DeeplinkHandlerState::Unsupported => "Unavailable on this build".to_owned(),
            DeeplinkHandlerState::Error(_) => "Check failed".to_owned(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct SettingsState {
    pub(crate) section: usize,
    pub(crate) focus: usize,
    pub(crate) hotkey: Option<HotkeyEditor>,
    pub(crate) deeplink: DeeplinkSettingsState,
    pub(crate) scroll_initialized: bool,
    /// Command selected in the Extensions tab's two-pane detail view.
    pub(crate) selected_command: Option<String>,
    pub(crate) show_application_details: bool,
    /// Open Animation dropdown state for the Open Camera command details.
    pub(crate) camera_animation: crate::views::camera::CameraSettingsState,
    /// Set when Settings was opened from Actions -> Configure Command so
    /// closing the window restores the selected launcher query.
    pub(crate) restore_search_selection: bool,
}

impl SettingsState {
    pub(crate) fn reset_open(&mut self) {
        self.show_application_details = false;
        self.hotkey = None;
        self.focus = 0;
        self.scroll_initialized = false;
        self.deeplink.state = DeeplinkHandlerState::Checking;
        self.deeplink.checking = true;
        self.deeplink.busy = false;
        self.deeplink.notice = None;
        self.deeplink.error = None;
        self.camera_animation = crate::views::camera::CameraSettingsState::default();
        crate::recorder::stop();
    }

    pub(crate) fn take_restore_search_selection(&mut self) -> bool {
        std::mem::take(&mut self.restore_search_selection)
    }
}

pub(crate) fn settings_spec() -> SharedWindowSpec<Launcher> {
    let options = WindowOptions::default()
        .visible(false)
        .transparent(cfg!(target_os = "macos"))
        .resizable(true)
        .min_size((SETTINGS_MIN_WIDTH, SETTINGS_MIN_HEIGHT));
    let titlebar = if cfg!(target_os = "windows") {
        Titlebar::new(SETTINGS_TITLEBAR_HEIGHT).controls(false)
    } else {
        Titlebar::new(SETTINGS_TITLEBAR_HEIGHT)
    };
    SharedWindowSpec::new(
        "settings",
        "ansa settings",
        (SETTINGS_WINDOW_WIDTH, SETTINGS_WINDOW_HEIGHT),
        settings_view,
    )
    .options(options)
    .titlebar(titlebar)
    .centered()
    .keep_running()
    .on_key(settings_on_key)
    .on_key_capture(settings_on_key_capture)
    .on_focus(|s, focused, _tx| {
        if !focused && s.settings.hotkey.is_some() {
            s.close_hotkey_editor();
        }
    })
    .on_mods(|s, mods, _tx| {
        if !cfg!(windows)
            && let Some(editor) = s.settings.hotkey.as_mut().filter(|editor| editor.recording)
        {
            editor.update_modifiers(modifier_mask(mods));
        }
    })
    .poll(|s: &mut Launcher, _now: f64, tx: &mut Tx| {
        let mut changed = s.poll_hotkey_recorder();
        let (ai_changed, ai_active) = crate::ai::poll_ai(s, tx);
        changed |= ai_changed;
        if ai_active {
            tx.wake_after(Duration::from_millis(33));
        }
        if cfg!(windows)
            && s.settings
                .hotkey
                .as_ref()
                .is_some_and(|editor| editor.recording)
        {
            tx.wake_after(Duration::from_millis(16));
        }
        changed
    })
    .on_close(settings_on_close)
}

fn settings_on_close(s: &mut Launcher, tx: &mut Tx) {
    s.close_hotkey_editor();
    s.ai.editing = false;
    let restore_selection = s.settings.take_restore_search_selection();
    s.settings.camera_animation = crate::views::camera::CameraSettingsState::default();
    s.on_settings_closed();
    s.process_pending_deeplinks(tx);
    if s.setup.is_none() && s.local.mode.is_none() && s.local.form.is_none() {
        s.query.focused = true;
        if restore_selection {
            s.query.set_selection(0, s.query.text.len());
        }
        tx.focus_when_shown("search", false);
    }
}

fn settings_on_key(s: &mut Launcher, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if crate::views::camera::camera_settings_key(s, ev, tx) {
        return true;
    }
    match &ev.key {
        Key::Escape => {
            if s.settings.hotkey.is_some() {
                s.close_hotkey_editor();
            } else {
                tx.close_window();
            }
            true
        }
        Key::Down if !s.ai.editing => {
            let len = SETTINGS_SECTIONS.len();
            s.settings.section = (s.settings.section + 1) % len;
            true
        }
        Key::Up if !s.ai.editing => {
            let len = SETTINGS_SECTIONS.len();
            s.settings.section = (s.settings.section + len - 1) % len;
            true
        }
        Key::Down | Key::Up => false,
        _ => false,
    }
}

fn settings_on_key_capture(s: &mut Launcher, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if let Some(editor) = s.settings.hotkey.as_ref() {
        let modifiers = modifier_mask(ev.mods);
        if ev.key == Key::Escape || (ev.key == Key::Enter && modifiers == 0) {
            s.close_hotkey_editor();
            return true;
        }
        if ev.key == Key::Tab && modifiers & !4 == 0 {
            s.close_hotkey_editor();
            return false;
        }
        if editor.recording {
            // Windows normally consumes the key in KeyGrab before it reaches
            // Rune. Don't form a second chord from a bypassed native event.
            if !cfg!(windows) && !matches!(ev.key, Key::Modifier { .. }) {
                let chord = chord_from_key_event(ev);
                s.apply_recorded_hotkey(chord.as_deref());
            }
            return true;
        }
    }
    crate::views::camera::camera_settings_key(s, ev, tx)
}

fn modifier_mask(mods: rune::Mods) -> u8 {
    let mac = cfg!(target_os = "macos");
    let ctrl = mods.ctrl || (mods.cmd && !mac);
    let super_key = mods.logo || (mods.cmd && mac);
    u8::from(ctrl)
        | (u8::from(mods.alt) << 1)
        | (u8::from(mods.shift) << 2)
        | (u8::from(super_key) << 3)
}

fn chord_from_key_event(ev: &KeyEvent) -> Option<String> {
    let mut parts = Vec::new();
    let modifiers = modifier_mask(ev.mods);
    for (bit, name) in [(1, "Ctrl"), (2, "Alt"), (4, "Shift"), (8, "Super")] {
        if modifiers & bit != 0 {
            parts.push(name);
        }
    }
    if parts.is_empty() {
        return None;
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
        _ => return None,
    };
    parts.push(&key);
    Some(parts.join("+"))
}

impl Launcher {
    pub(crate) fn open_hotkey_editor(&mut self, target: ShortcutKind) {
        self.close_hotkey_editor();
        let start_error = crate::recorder::start(true).err();
        self.settings.hotkey = Some(HotkeyEditor {
            target,
            recording: start_error.is_none(),
            message: start_error,
            modifier_preview: 0,
            modifiers_captured: false,
        });
    }

    pub(crate) fn close_hotkey_editor(&mut self) {
        if self
            .settings
            .hotkey
            .take()
            .is_some_and(|editor| editor.recording)
        {
            crate::recorder::stop();
        }
    }

    fn apply_recorded_hotkey(&mut self, chord: Option<&str>) {
        let Some(editor) = self.settings.hotkey.as_mut() else {
            return;
        };
        let binding = match chord.map(HotkeyBinding::parse) {
            Some(Ok(binding)) => binding,
            Some(Err(error)) => {
                editor.message = Some(error.to_string());
                return;
            }
            None => {
                editor.message = Some("Press a modifier and a supported key together.".to_owned());
                return;
            }
        };
        editor.modifiers_captured |= editor.modifier_preview != 0;
        editor.modifier_preview = 0;
        let target = editor.target;
        let message = self.save_hotkey(target, binding).err();
        if let Some(editor) = self.settings.hotkey.as_mut() {
            editor.message = message;
        }
    }

    pub(crate) fn reset_hotkey(&mut self, target: ShortcutKind) {
        self.close_hotkey_editor();
        let key = target.setting_key().unwrap_or(SettingKey::Hotkey);
        let SettingValue::Hotkey(default) = key.default_value() else {
            return;
        };
        let result = HotkeyBinding::parse(&default)
            .map_err(|error| error.to_string())
            .and_then(|binding| self.save_hotkey(target, binding));
        if let Err(error) = result {
            self.settings.hotkey = Some(HotkeyEditor {
                target,
                recording: false,
                message: Some(error),
                modifier_preview: 0,
                modifiers_captured: false,
            });
        }
    }

    pub(crate) fn cycle_hotkey_side(&mut self, target: ShortcutKind, family: &str) {
        if !self
            .settings
            .hotkey
            .as_ref()
            .is_some_and(|editor| editor.target == target)
        {
            return;
        }
        let Some(binding) = self.hotkeys.binding(target) else {
            return;
        };
        let names = match family {
            "ctrl" => ["Ctrl", "LCtrl", "RCtrl"],
            "alt" => ["Alt", "LAlt", "RAlt"],
            "shift" => ["Shift", "LShift", "RShift"],
            "super" => ["Super", "LSuper", "RSuper"],
            _ => return,
        };
        let canonical = binding.canonical();
        let mut parts: Vec<_> = canonical.split('+').collect();
        let Some((_, modifiers)) = parts.split_last_mut() else {
            return;
        };
        let Some((part, index)) = modifiers.iter_mut().find_map(|part| {
            names
                .iter()
                .position(|name| *name == *part)
                .map(|index| (part, index))
        }) else {
            return;
        };
        *part = names[(index + 1) % names.len()];
        self.apply_recorded_hotkey(Some(&parts.join("+")));
    }

    /// Some native routes grab a registered shortcut before the window sees
    /// its key event. Route those presses to the recorder while it's active.
    pub(crate) fn record_registered_hotkey(&mut self, kind: ShortcutKind) -> bool {
        if !self
            .settings
            .hotkey
            .as_ref()
            .is_some_and(|editor| editor.recording)
        {
            return false;
        }
        if let Some(binding) = self.hotkeys.binding(kind) {
            self.apply_recorded_hotkey(Some(&binding.canonical()));
        }
        true
    }

    fn save_hotkey(&mut self, target: ShortcutKind, binding: HotkeyBinding) -> Result<(), String> {
        let key = target.setting_key().unwrap_or(SettingKey::Hotkey);
        let driver = self
            .driver
            .as_ref()
            .ok_or_else(|| "Storage is unavailable".to_owned())?;
        let revision = driver
            .get_setting(key)
            .map_err(|error| error.to_string())?
            .and_then(|snapshot| snapshot.revision);
        self.hotkeys.rebind(target, binding, |chord| {
            driver
                .set_setting(key, &SettingValue::Hotkey(chord.canonical()), revision)
                .map(|_| ())
                .map_err(|error| error.to_string())
        })?;
        let canonical = binding.canonical();
        match target {
            ShortcutKind::ClipboardHistory => {
                self.local.clipboard_settings.history_shortcut = canonical;
            }
            ShortcutKind::ClipboardSequential => {
                self.local.clipboard_settings.sequential_shortcut = canonical;
            }
            ShortcutKind::Summon => {
                if let Some(settings) = self.persisted_settings.as_mut() {
                    settings.hotkey = canonical;
                }
            }
        }
        Ok(())
    }

    /// Drains the Windows key-grab camera while a shortcut editor is open.
    pub(crate) fn poll_hotkey_recorder(&mut self) -> bool {
        let Some(editor) = self.settings.hotkey.as_ref() else {
            return false;
        };
        if !editor.recording {
            return false;
        }
        let mut changed = false;
        for (event, chord) in crate::recorder::take() {
            changed = true;
            match event {
                crate::recorder::Recorded::Escape | crate::recorder::Recorded::Confirm => {
                    self.close_hotkey_editor();
                    return true;
                }
                crate::recorder::Recorded::Chord => {
                    self.apply_recorded_hotkey(chord.as_deref());
                }
                crate::recorder::Recorded::Modifiers(mask) => {
                    if let Some(editor) = self.settings.hotkey.as_mut() {
                        editor.update_modifiers(mask);
                    }
                }
                crate::recorder::Recorded::Unusable => {
                    self.apply_recorded_hotkey(None);
                }
            }
        }
        changed
    }

    pub(crate) fn set_demo_taskbar_window(&mut self, enabled: bool) {
        self.demo_taskbar_window = enabled;
        if let Ok(slot) = self.main_window.lock()
            && let Some(window) = slot.as_ref()
        {
            window.set_always_on_top(!enabled);
        }
    }
}

impl HotkeyEditor {
    fn update_modifiers(&mut self, mask: u8) {
        if mask == 0 {
            self.modifiers_captured = false;
        }
        if !self.modifiers_captured {
            self.modifier_preview = mask;
        }
    }
}

pub(crate) fn shortcut_status_label(launcher: &Launcher, kind: ShortcutKind) -> String {
    let label = launcher.hotkeys.label(kind);
    let status = match kind {
        ShortcutKind::Summon => launcher
            .hotkeys
            .primary
            .as_ref()
            .map(|registration| registration.status()),
        ShortcutKind::ClipboardHistory => launcher
            .hotkeys
            .history
            .as_ref()
            .map(|registration| registration.status()),
        ShortcutKind::ClipboardSequential => launcher
            .hotkeys
            .sequential
            .as_ref()
            .map(|registration| registration.status()),
    };
    match status {
        Some(HotkeyStatus::Registered) => label,
        Some(HotkeyStatus::Suspended) => format!("{label} (suspended)"),
        Some(HotkeyStatus::Degraded(reason)) | Some(HotkeyStatus::Unsupported(reason)) => {
            format!("{label} ({reason})")
        }
        None => format!("{label} (unavailable)"),
    }
}

pub(crate) fn section_controls(launcher: &Launcher) -> Vec<PreferenceControl> {
    use PreferenceControl::*;
    match launcher.settings.section {
        3 => vec![Strip, Favorites, Suggestions, Commands, Runs, Navigation],
        4 => {
            let mut controls = vec![Usage, Reset];
            if cfg!(windows) {
                controls.insert(1, WindowsKey);
            }
            controls
        }
        8 => vec![ClearUsage, RemoveMissing],
        _ => Vec::new(),
    }
}
