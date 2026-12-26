//! Settings window state, hotkey recorder and preference actions.

use std::time::Duration;

use ansa_platform_api::host_lifecycle::HostBackend;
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
    pub(crate) draft: String,
    pub(crate) binding: Option<HotkeyBinding>,
    pub(crate) message: Option<String>,
    pub(crate) valid: bool,
    pub(crate) modifier_preview: u8,
    pub(crate) modifiers_captured: bool,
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
    /// Open Animation dropdown state for the Open Camera command details.
    pub(crate) camera_animation: crate::views::camera::CameraSettingsState,
    /// Set when Settings was opened from Actions -> Configure Command so
    /// closing the window restores the selected launcher query.
    pub(crate) restore_search_selection: bool,
}

impl SettingsState {
    pub(crate) fn reset_open(&mut self) {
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
    .poll(|s: &mut Launcher, _now: f64, tx: &mut Tx| {
        let mut changed = s.poll_hotkey_recorder();
        let (ai_changed, ai_active) = crate::ai::poll_ai(s, tx);
        changed |= ai_changed;
        if ai_active {
            tx.wake_after(Duration::from_millis(33));
        }
        if s.settings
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
    s.settings.hotkey = None;
    s.ai.editing = false;
    crate::recorder::stop();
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
    if s.settings.hotkey.is_some() {
        return settings_hotkey_key(s, ev, tx);
    }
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
    if s.settings.hotkey.is_some() {
        #[cfg(not(windows))]
        {
            return settings_hotkey_key(s, ev, tx);
        }
        #[cfg(windows)]
        {
            let _ = (ev, tx);
            return false;
        }
    }
    crate::views::camera::camera_settings_key(s, ev, tx)
}

fn settings_hotkey_key(s: &mut Launcher, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(editor) = s.settings.hotkey.as_ref() else {
        return false;
    };
    if ev.key == Key::Escape {
        s.close_hotkey_editor();
        return true;
    }
    if ev.key == Key::Enter {
        s.confirm_hotkey_editor();
        return true;
    }
    if !editor.recording {
        return false;
    }
    if let Key::Modifier { .. } = ev.key {
        return true;
    }
    let Some(chord) = chord_from_key_event(ev) else {
        if let Some(editor) = s.settings.hotkey.as_mut() {
            editor.message = Some("Press at least one modifier and a key combination.".to_owned());
        }
        return true;
    };
    s.set_hotkey_draft(&chord);
    let _ = tx;
    true
}

pub(crate) fn chord_from_key_event(ev: &KeyEvent) -> Option<String> {
    let mut parts = Vec::new();
    let mac = cfg!(target_os = "macos");
    if ev.mods.ctrl || (ev.mods.cmd && !mac) {
        parts.push("Ctrl".to_owned());
    }
    if ev.mods.alt {
        parts.push("Alt".to_owned());
    }
    if ev.mods.shift {
        parts.push("Shift".to_owned());
    }
    if ev.mods.logo || (ev.mods.cmd && mac) {
        parts.push("Super".to_owned());
    }
    if parts.is_empty() {
        return None;
    }
    let key = match &ev.key {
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
        Key::Text(text) if text.eq_ignore_ascii_case(" ") => "Space".to_owned(),
        _ => return None,
    };
    parts.push(key);
    Some(parts.join("+"))
}

impl Launcher {
    pub(crate) fn open_hotkey_editor(&mut self, target: ShortcutKind) {
        let draft = match target {
            ShortcutKind::Summon => self.hotkeys.label(ShortcutKind::Summon),
            ShortcutKind::ClipboardHistory => {
                self.local.clipboard_settings.history_shortcut.clone()
            }
            ShortcutKind::ClipboardSequential => {
                self.local.clipboard_settings.sequential_shortcut.clone()
            }
        };
        let start_error = crate::recorder::start().err();
        let binding = HotkeyBinding::parse(&draft).ok();
        // Keep drafts in the portable canonical spelling; the overlay renders
        // native names per platform, and side cycling edits canonical tokens.
        let draft = binding.map(HotkeyBinding::canonical).unwrap_or(draft);
        let mut editor = HotkeyEditor {
            target,
            recording: start_error.is_none(),
            draft: draft.clone(),
            binding,
            message: start_error,
            valid: true,
            modifier_preview: 0,
            modifiers_captured: false,
        };
        if editor.message.is_none() && binding.is_none() {
            editor.valid = false;
            editor.message = Some(format!("Stored shortcut {draft:?} is invalid"));
        }
        self.settings.hotkey = Some(editor);
    }

    pub(crate) fn close_hotkey_editor(&mut self) {
        self.settings.hotkey = None;
        crate::recorder::stop();
    }

    pub(crate) fn set_hotkey_draft(&mut self, text: &str) {
        let Some(editor) = self.settings.hotkey.as_mut() else {
            return;
        };
        editor.draft = text.to_owned();
        match HotkeyBinding::parse(text) {
            Ok(binding) => {
                editor.binding = Some(binding);
                editor.message = None;
                editor.valid = true;
                let target = editor.target;
                let probe = self.hotkeys.probe(target, binding);
                if let Some(editor) = self.settings.hotkey.as_mut() {
                    match probe {
                        Ok(()) => {
                            editor.valid = true;
                            editor.message = None;
                        }
                        Err(error) => {
                            editor.valid = false;
                            editor.message = Some(error);
                        }
                    }
                }
            }
            Err(error) => {
                editor.binding = None;
                editor.valid = false;
                editor.message = Some(error.to_string());
            }
        }
    }

    pub(crate) fn cycle_hotkey_side(&mut self, family: &str) {
        let Some(editor) = self.settings.hotkey.as_ref() else {
            return;
        };
        let draft = editor.draft.clone();
        let mut parts: Vec<String> = draft.split('+').map(str::to_owned).collect();
        let names = match family {
            "ctrl" | "control" => ["Ctrl", "LCtrl", "RCtrl"],
            "alt" | "option" => ["Alt", "LAlt", "RAlt"],
            "shift" => ["Shift", "LShift", "RShift"],
            "super" | "win" | "cmd" => ["Super", "LSuper", "RSuper"],
            _ => return,
        };
        let mut found = false;
        for part in &mut parts {
            if let Some(index) = names
                .iter()
                .position(|name| name.eq_ignore_ascii_case(part))
            {
                *part = names[(index + 1) % names.len()].to_owned();
                found = true;
                break;
            }
        }
        if !found {
            return;
        }
        let next = parts.join("+");
        self.set_hotkey_draft(&next);
    }

    pub(crate) fn confirm_hotkey_editor(&mut self) -> bool {
        let Some(editor) = self.settings.hotkey.as_ref() else {
            return false;
        };
        let target = editor.target;
        let Some(binding) = editor.binding else {
            return false;
        };
        if !editor.valid {
            return false;
        }
        let key = target.setting_key().unwrap_or(SettingKey::Hotkey);
        let revision = self.driver.as_ref().and_then(|driver| {
            driver
                .get_setting(key)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision)
        });
        let save_result = {
            let driver = self.driver.as_ref();
            self.hotkeys.rebind(target, binding, |chord| {
                let driver = driver.ok_or_else(|| "Storage is unavailable".to_owned())?;
                driver
                    .set_setting(key, &SettingValue::Hotkey(chord.canonical()), revision)
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            })
        };
        match save_result {
            Ok(()) => {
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
                            settings.hotkey = canonical.clone();
                        }
                    }
                }
                self.close_hotkey_editor();
                true
            }
            Err(error) => {
                if let Some(editor) = self.settings.hotkey.as_mut() {
                    editor.message = Some(error);
                    editor.valid = false;
                }
                false
            }
        }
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
                crate::recorder::Recorded::Escape => {
                    self.close_hotkey_editor();
                    return true;
                }
                crate::recorder::Recorded::Confirm => {
                    self.confirm_hotkey_editor();
                    if self.settings.hotkey.is_none() {
                        return true;
                    }
                }
                crate::recorder::Recorded::Chord => {
                    if let Some(chord) = chord {
                        if let Some(editor) = self.settings.hotkey.as_mut() {
                            editor.modifier_preview = 0;
                            editor.modifiers_captured = true;
                        }
                        self.set_hotkey_draft(&chord);
                    }
                }
                crate::recorder::Recorded::Modifiers(mask) => {
                    if let Some(editor) = self.settings.hotkey.as_mut() {
                        if mask == 0 {
                            editor.modifiers_captured = false;
                            editor.modifier_preview = 0;
                        } else if !editor.modifiers_captured {
                            editor.modifier_preview = mask;
                        }
                    }
                }
                crate::recorder::Recorded::Unusable => {
                    if let Some(editor) = self.settings.hotkey.as_mut() {
                        editor.message =
                            Some("Press at least one modifier and a key combination.".to_owned());
                    }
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
    pub(crate) fn preview_label(&self) -> String {
        if self.modifier_preview != 0 && !self.modifiers_captured {
            let mut parts = Vec::new();
            if self.modifier_preview & 1 != 0 {
                parts.push(crate::platform_ui::hotkey_modifier_name("ctrl"));
            }
            if self.modifier_preview & 2 != 0 {
                parts.push(crate::platform_ui::hotkey_modifier_name("alt"));
            }
            if self.modifier_preview & 4 != 0 {
                parts.push(crate::platform_ui::hotkey_modifier_name("shift"));
            }
            if self.modifier_preview & 8 != 0 {
                parts.push(crate::platform_ui::hotkey_modifier_name("super"));
            }
            parts.push("…");
            return parts.join("+");
        }
        self.binding
            .map(|binding| binding.display(HostBackend::current()))
            .unwrap_or_else(|| {
                self.draft
                    .split('+')
                    .map(crate::platform_ui::hotkey_token_label)
                    .collect::<Vec<_>>()
                    .join("+")
            })
    }

    pub(crate) fn target_label(&self) -> &'static str {
        match self.target {
            ShortcutKind::Summon => "Launcher shortcut",
            ShortcutKind::ClipboardHistory => "Clipboard history shortcut",
            ShortcutKind::ClipboardSequential => "Sequential paste shortcut",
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
