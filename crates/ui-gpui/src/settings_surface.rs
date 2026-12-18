//! Native Settings window.
//!
//! Opens as its own ordinary, resizable, minimizable/maximizable top-level
//! window grouped with ANSA in the taskbar/dock. The visual hierarchy follows
//! the React reference; all values and actions remain backed by the launcher's
//! existing preferences, theme, glass and integration controls.

use crate::design::Tokens;
use crate::home::{PreferenceControl, SETTINGS};
use crate::launcher_view::icon_control;
use crate::visual::{Icon, Palette};
use crate::*;
use ansa_storage::{LauncherPreferences, WindowMode};
use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, FocusHandle, FontWeight, Render, ScrollHandle,
    SharedString, Stateful, WeakEntity, Window, WindowBackgroundAppearance, WindowControlArea, div,
    px,
};
use gpui_kit::component::FocusableExt as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};

pub(crate) const SETTINGS_WINDOW_WIDTH: f32 = 920.;
pub(crate) const SETTINGS_WINDOW_HEIGHT: f32 = 620.;
pub(crate) const SETTINGS_MIN_WIDTH: f32 = 680.;
pub(crate) const SETTINGS_MIN_HEIGHT: f32 = 440.;
pub(crate) const SETTINGS_SIDEBAR_WIDTH: f32 = 208.;

const SECTION_GENERAL: usize = 0;
const SECTION_APPEARANCE: usize = 1;
const SECTION_HOME: usize = 2;
const SECTION_QUICK_BAR: usize = 3;
const SECTION_BEHAVIOR: usize = 4;
const SECTION_INTEGRATION: usize = 5;
const SECTION_MAINTENANCE: usize = 6;

const SECTIONS: [(&str, &str); 7] = [
    ("General", "general"),
    ("Appearance", "appearance"),
    ("Home", "home"),
    ("Quick bar", "quick-bar"),
    ("Behavior", "behavior"),
    ("Integration", "integration"),
    ("Maintenance", "maintenance"),
];

const HOME_CONTROLS: [PreferenceControl; 6] = [
    PreferenceControl::Strip,
    PreferenceControl::Favorites,
    PreferenceControl::Suggestions,
    PreferenceControl::Commands,
    PreferenceControl::Runs,
    PreferenceControl::Navigation,
];

const QUICK_BAR_CONTROLS: [PreferenceControl; 6] = [
    PreferenceControl::QuickBar,
    PreferenceControl::QuickClipboard,
    PreferenceControl::QuickCalculator,
    PreferenceControl::QuickSnippets,
    PreferenceControl::QuickScripts,
    PreferenceControl::QuickWindows,
];

const BEHAVIOR_CONTROLS: [PreferenceControl; 2] =
    [PreferenceControl::Usage, PreferenceControl::Reset];

const MAINTENANCE_CONTROLS: [PreferenceControl; 2] = [
    PreferenceControl::ClearUsage,
    PreferenceControl::RemoveMissing,
];

pub(crate) struct SettingsWindow {
    launcher: WeakEntity<Launcher>,
    focus_handle: FocusHandle,
    section: usize,
    focus: usize,
    /// Keyboard focus is revealed only after Tab or arrow navigation; opening
    /// a section with the mouse leaves every row visually neutral.
    focus_visible: bool,
    scroll: ScrollHandle,
    hotkey_editor_open: bool,
    hotkey_recording: bool,
    hotkey_generation: u64,
    hotkey_draft: Option<String>,
    /// Modifier keys physically held while recording, shown as keycaps until
    /// a complete chord replaces the preview.
    hotkey_modifier_preview: u8,
    /// Set after a chord is captured so releasing its modifiers does not bring
    /// back the partial modifier preview.
    hotkey_modifiers_captured: bool,
    hotkey_valid: bool,
    hotkey_message: Option<String>,
    hotkey_feedback: Option<(String, bool)>,
    applied_icon_light: Option<bool>,
}

struct Snapshot {
    palette: Palette,
    tokens: Tokens,
    light: bool,
    glass: bool,
    prefs: LauncherPreferences,
    appearance_notice: Option<String>,
    status: crate::home::SettingsSummary,
    summon: String,
}

impl SettingsWindow {
    pub(crate) fn new(
        launcher: WeakEntity<Launcher>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        compat::focus(window, &focus_handle, cx);
        Self {
            launcher,
            focus_handle,
            section: SECTION_GENERAL,
            focus: 0,
            focus_visible: false,
            scroll: ScrollHandle::new(),
            hotkey_editor_open: false,
            hotkey_recording: false,
            hotkey_generation: 0,
            hotkey_draft: None,
            hotkey_modifier_preview: 0,
            hotkey_modifiers_captured: false,
            hotkey_valid: true,
            hotkey_message: None,
            hotkey_feedback: None,
            applied_icon_light: None,
        }
    }

    fn snapshot(&self, cx: &App) -> Option<Snapshot> {
        let entity = self.launcher.upgrade()?;
        let launcher = entity.read(cx);
        let palette = Palette::for_window(launcher.light, launcher.glass);
        Some(Snapshot {
            palette,
            tokens: Tokens::new(palette),
            light: launcher.light,
            glass: launcher.glass,
            prefs: launcher.home.preferences.clone(),
            appearance_notice: launcher.appearance_notice.clone(),
            status: launcher.settings_summary(),
            summon: launcher.summon_label(),
        })
    }

    fn update_launcher(
        &self,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Launcher, &mut Context<Launcher>),
    ) {
        if let Some(entity) = self.launcher.upgrade() {
            entity.update(cx, |launcher, cx| f(launcher, cx));
        }
    }

    fn apply(&mut self, control: PreferenceControl, cx: &mut Context<Self>) {
        self.update_launcher(cx, move |launcher, cx| {
            launcher.apply_preference(control, cx);
        });
        cx.notify();
    }

    fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.update_launcher(cx, |launcher, cx| launcher.toggle_theme(cx));
        cx.notify();
    }

    fn toggle_glass(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut effective = false;
        self.update_launcher(cx, |launcher, cx| {
            launcher.toggle_glass_deferred(cx);
            effective = launcher.glass;
        });
        window.set_background_appearance(if effective {
            WindowBackgroundAppearance::Blurred
        } else {
            WindowBackgroundAppearance::Opaque
        });
        cx.notify();
    }

    fn current_summon_label(&self, cx: &App) -> String {
        self.launcher
            .upgrade()
            .map(|entity| entity.read(cx).summon_label())
            .unwrap_or_else(|| "Ctrl+Space".to_owned())
    }

    fn open_hotkey_editor(&mut self, cx: &mut Context<Self>) {
        self.focus = 1;
        self.hotkey_editor_open = true;
        self.hotkey_recording = true;
        self.hotkey_draft = Some(self.current_summon_label(cx));
        self.hotkey_modifier_preview = 0;
        self.hotkey_modifiers_captured = false;
        self.hotkey_valid = true;
        self.hotkey_message = None;
        self.hotkey_feedback = None;
        self.start_hotkey_capture(cx);
        cx.notify();
    }

    fn cancel_hotkey_editor(&mut self, cx: &mut Context<Self>) {
        self.close_hotkey_editor(cx);
    }

    fn close_hotkey_editor(&mut self, cx: &mut Context<Self>) {
        self.hotkey_generation = self.hotkey_generation.wrapping_add(1);
        self.hotkey_recording = false;
        self.hotkey_editor_open = false;
        self.hotkey_modifier_preview = 0;
        self.hotkey_modifiers_captured = false;
        self.hotkey_valid = true;
        self.hotkey_message = None;
        crate::recorder::stop();
        cx.notify();
    }

    fn start_hotkey_capture(&mut self, cx: &mut Context<Self>) {
        if !self.hotkey_recording {
            return;
        }
        self.hotkey_generation = self.hotkey_generation.wrapping_add(1);
        let generation = self.hotkey_generation;
        if let Err(error) = crate::recorder::start() {
            self.hotkey_recording = false;
            self.hotkey_message = Some(error);
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
                let keep_recording = this
                    .update(cx, |this, cx| this.poll_hotkey_capture(generation, cx))
                    .unwrap_or(false);
                if !keep_recording {
                    break;
                }
            }
        })
        .detach();
    }

    fn poll_hotkey_capture(&mut self, generation: u64, cx: &mut Context<Self>) -> bool {
        if !self.hotkey_recording || self.hotkey_generation != generation {
            if self.hotkey_generation != generation {
                crate::recorder::stop();
            }
            return false;
        }
        for (event, chord) in crate::recorder::take() {
            match event {
                crate::recorder::Recorded::Escape => {
                    self.cancel_hotkey_editor(cx);
                    return false;
                }
                crate::recorder::Recorded::Confirm => {
                    if !self.confirm_hotkey_draft(cx) {
                        return false;
                    }
                }
                crate::recorder::Recorded::Chord => {
                    if let Some(chord) = chord {
                        self.hotkey_modifier_preview = 0;
                        self.hotkey_modifiers_captured = true;
                        self.preview_hotkey_text(&chord, cx);
                    }
                }
                crate::recorder::Recorded::Modifiers(mask) => {
                    if mask == 0 {
                        self.hotkey_modifiers_captured = false;
                        if self.hotkey_modifier_preview != 0 {
                            self.hotkey_modifier_preview = 0;
                            cx.notify();
                        }
                    } else if !self.hotkey_modifiers_captured
                        && self.hotkey_modifier_preview != mask
                    {
                        self.hotkey_modifier_preview = mask;
                        self.hotkey_message = None;
                        cx.notify();
                    }
                }
                crate::recorder::Recorded::Unusable => {
                    self.hotkey_message =
                        Some("Press at least one modifier and a key combination.".to_owned());
                    cx.notify();
                }
            }
        }
        self.hotkey_recording
    }

    fn native_hotkey_label(text: &str) -> String {
        ansa_platform_api::hotkey::HotkeyBinding::parse(text)
            .map(|binding| {
                binding.display(ansa_platform_api::host_lifecycle::HostBackend::current())
            })
            .unwrap_or_else(|_| text.to_owned())
    }

    /// Validates a candidate produced by the recorder and updates the draft
    /// keycaps immediately. Nothing is registered or persisted until Enter.
    fn preview_hotkey_text(&mut self, text: &str, cx: &mut Context<Self>) -> bool {
        let candidate = match ansa_onboarding::Shortcut::parse(text) {
            Ok(candidate) => candidate,
            Err(error) => {
                self.hotkey_draft = Some(Self::native_hotkey_label(text));
                self.hotkey_valid = false;
                self.hotkey_message = Some(error.to_string());
                cx.notify();
                return false;
            }
        };
        let result = self
            .launcher
            .upgrade()
            .map(|entity| entity.update(cx, |launcher, _| launcher.validate_shortcut(&candidate)));
        match result {
            Some(Ok(binding)) => {
                self.hotkey_draft = Some(
                    binding.display(ansa_platform_api::host_lifecycle::HostBackend::current()),
                );
                self.hotkey_valid = true;
                self.hotkey_message = None;
                cx.notify();
                true
            }
            Some(Err(error)) => {
                self.hotkey_draft = Some(Self::native_hotkey_label(text));
                self.hotkey_valid = false;
                self.hotkey_message = Some(format!("Cannot use this shortcut: {error}"));
                cx.notify();
                false
            }
            None => {
                self.hotkey_valid = false;
                self.hotkey_message = Some("ANSA is unavailable.".to_owned());
                cx.notify();
                false
            }
        }
    }

    /// Commits the validated draft when Enter is pressed. Returns true to keep
    /// the recorder open after a failure so the user can pick another chord.
    fn confirm_hotkey_draft(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(draft) = self.hotkey_draft.clone() else {
            self.close_hotkey_editor(cx);
            return false;
        };
        if !self.hotkey_valid {
            cx.notify();
            return true;
        }
        if draft == self.current_summon_label(cx) {
            self.close_hotkey_editor(cx);
            return false;
        }
        let candidate = match ansa_onboarding::Shortcut::parse(&draft) {
            Ok(candidate) => candidate,
            Err(error) => {
                self.hotkey_valid = false;
                self.hotkey_message = Some(error.to_string());
                cx.notify();
                return true;
            }
        };
        let result = self.launcher.upgrade().map(|entity| {
            entity.update(cx, |launcher, cx| {
                let result = launcher.apply_shortcut(candidate);
                cx.notify();
                result
            })
        });
        match result {
            Some(Ok(())) => {
                self.hotkey_feedback = Some(("Shortcut updated".to_owned(), false));
                self.hotkey_message = None;
                self.close_hotkey_editor(cx);
                false
            }
            Some(Err(error)) => {
                self.hotkey_valid = false;
                self.hotkey_message = Some(error);
                cx.notify();
                true
            }
            None => {
                self.hotkey_message = Some("ANSA is unavailable.".to_owned());
                cx.notify();
                true
            }
        }
    }

    fn reset_hotkey(&mut self, cx: &mut Context<Self>) {
        self.focus = 1;
        let default = ansa_onboarding::Shortcut::documented_default();
        let display = default.display();
        let result = self.launcher.upgrade().map(|entity| {
            entity.update(cx, |launcher, cx| {
                let result = launcher.apply_shortcut(default);
                cx.notify();
                result
            })
        });
        match result {
            Some(Ok(())) => {
                self.hotkey_feedback =
                    Some((format!("Default shortcut restored: {display}"), false));
                self.hotkey_draft = Some(Self::native_hotkey_label(&display));
                self.hotkey_valid = true;
                self.hotkey_message = None;
            }
            Some(Err(error)) => {
                self.hotkey_feedback = Some((format!("Could not reset shortcut: {error}"), true));
            }
            None => {
                self.hotkey_feedback = Some((
                    "Could not reset shortcut: ANSA is unavailable.".to_owned(),
                    true,
                ));
            }
        }
        cx.notify();
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hotkey_editor_open {
            self.close_hotkey_editor(cx);
        } else {
            crate::recorder::stop();
            window.remove_window();
            cx.notify();
        }
    }

    fn select_section(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.hotkey_editor_open {
            self.close_hotkey_editor(cx);
        }
        self.section = index.min(SECTIONS.len() - 1);
        self.focus = 0;
        self.focus_visible = false;
        self.scroll.scroll_to_item(0);
        compat::focus(window, &self.focus_handle, cx);
        cx.notify();
    }

    fn row_count(section: usize) -> usize {
        match section {
            SECTION_GENERAL => 3,
            SECTION_APPEARANCE => 2,
            SECTION_HOME => HOME_CONTROLS.len(),
            SECTION_QUICK_BAR => QUICK_BAR_CONTROLS.len(),
            SECTION_BEHAVIOR => BEHAVIOR_CONTROLS.len(),
            SECTION_INTEGRATION => 0,
            SECTION_MAINTENANCE => MAINTENANCE_CONTROLS.len(),
            _ => 0,
        }
    }

    fn row_control(section: usize, row: usize) -> Option<PreferenceControl> {
        match section {
            SECTION_GENERAL => (row == 2).then_some(PreferenceControl::WindowsKey),
            SECTION_HOME => HOME_CONTROLS.get(row).copied(),
            SECTION_QUICK_BAR => QUICK_BAR_CONTROLS.get(row).copied(),
            SECTION_BEHAVIOR => BEHAVIOR_CONTROLS.get(row).copied(),
            SECTION_MAINTENANCE => MAINTENANCE_CONTROLS.get(row).copied(),
            _ => None,
        }
    }

    fn move_selection(&mut self, delta: i32, cx: &mut Context<Self>) {
        if delta == 0 {
            return;
        }
        let forward = delta > 0;
        let section = self.section.min(SECTIONS.len() - 1);
        let rows = Self::row_count(section);
        if !self.focus_visible {
            self.focus_visible = true;
            self.focus = if forward { 0 } else { rows.saturating_sub(1) };
            self.scroll.scroll_to_item(self.focus);
            cx.notify();
            return;
        }
        if rows > 0 {
            let next = self.focus as i32 + delta;
            if next >= 0 && (next as usize) < rows {
                self.focus = next as usize;
                self.scroll.scroll_to_item(self.focus);
                cx.notify();
                return;
            }
        }
        // Move to the next/previous section that has focusable rows.
        let mut candidate = section as i32;
        for _ in 0..SECTIONS.len() {
            candidate =
                (candidate + if forward { 1 } else { -1 }).rem_euclid(SECTIONS.len() as i32);
            let rows = Self::row_count(candidate as usize);
            if rows > 0 {
                self.section = candidate as usize;
                self.focus = if forward { 0 } else { rows - 1 };
                self.scroll.scroll_to_item(self.focus);
                cx.notify();
                return;
            }
        }
    }

    fn activate_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus_visible {
            self.focus_visible = true;
            self.focus = 0;
            self.scroll.scroll_to_item(0);
            cx.notify();
            return;
        }
        let section = self.section.min(SECTIONS.len() - 1);
        match section {
            SECTION_GENERAL => match self.focus {
                0 => {
                    let compact = self
                        .launcher
                        .upgrade()
                        .map(|entity| {
                            entity.read(cx).home.preferences.window_mode == WindowMode::Compact
                        })
                        .unwrap_or(false);
                    self.apply(
                        if compact {
                            PreferenceControl::Expanded
                        } else {
                            PreferenceControl::Compact
                        },
                        cx,
                    );
                }
                1 => self.open_hotkey_editor(cx),
                2 => self.apply(PreferenceControl::WindowsKey, cx),
                _ => {}
            },
            SECTION_APPEARANCE => {
                if self.focus == 0 {
                    self.toggle_theme(cx);
                } else {
                    self.toggle_glass(window, cx);
                }
            }
            _ => {
                if let Some(control) = Self::row_control(section, self.focus) {
                    self.apply(control, cx);
                }
            }
        }
    }

    /// One shortcut keycap. Modifier keycaps are clickable in the popover so
    /// a captured combination can be edited without re-recording it.
    fn shortcut_keycap(
        id: impl Into<ElementId>,
        label: impl Into<String>,
        primary: bool,
        active: bool,
        tokens: Tokens,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .h(px(30.))
            .min_w(px(30.))
            .px(px(9.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .border_1()
            .border_color(if active && !primary {
                tokens.accent.opacity(0.85)
            } else {
                tokens.line_strong
            })
            .bg(tokens.raised)
            .font_family(visual::MONO)
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(13.))
            .text_color(tokens.ink)
            .child(label.into())
    }

    /// ShortcutDisplay: modifier(s) plus the primary key as individual caps.
    fn shortcut_display(
        &self,
        labels: &[String],
        active: bool,
        modifiers_only: bool,
        tokens: Tokens,
        cx: &mut Context<Self>,
    ) -> Div {
        let last_index = labels.len().saturating_sub(1);
        div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .children(labels.iter().enumerate().map(|(index, label)| {
                let primary = !modifiers_only && index == last_index;
                let cap = Self::shortcut_keycap(
                    ("hotkey-editor-key", index),
                    label.clone(),
                    primary,
                    active,
                    tokens,
                );
                if primary {
                    cap.into_any_element()
                } else {
                    let label = label.clone();
                    cap.cursor_pointer()
                        .hover(move |style| style.bg(tokens.hover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let current = this
                                .hotkey_draft
                                .clone()
                                .unwrap_or_else(|| this.current_summon_label(cx));
                            if let Some(next) = toggle_hotkey_modifier(&current, &label) {
                                this.preview_hotkey_text(&next, cx);
                            }
                        }))
                        .into_any_element()
                }
            }))
    }

    /// ShortcutRecorderPopover: Raycast-style floating recorder surface.
    fn shortcut_recorder_popover(
        &self,
        snapshot: &Snapshot,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let tokens = snapshot.tokens;
        let draft = self
            .hotkey_draft
            .clone()
            .unwrap_or_else(|| snapshot.summon.clone());
        let modifiers_only = self.hotkey_modifier_preview != 0;
        let labels: Vec<String> = if modifiers_only {
            modifier_preview_labels(self.hotkey_modifier_preview)
                .into_iter()
                .map(str::to_owned)
                .collect()
        } else {
            draft.split('+').map(str::to_owned).collect()
        };
        let keys =
            self.shortcut_display(&labels, self.hotkey_recording, modifiers_only, tokens, cx);
        let hint: AnyElement = if let Some(message) = self.hotkey_message.as_ref() {
            div()
                .px(px(18.))
                .text_center()
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(tokens.danger)
                .child(message.clone())
                .into_any_element()
        } else {
            let info = with_shortcut_tooltip(
                div()
                    .id("settings-hotkey-info")
                    .size(px(16.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(visual::icon(Icon::Info, 13., tokens.faint)),
                "Hold one or more modifiers and press a key to record a shortcut. Click a modifier keycap to toggle it. Enter saves · Esc cancels.",
            );
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .text_size(px(12.))
                .line_height(px(17.))
                .text_color(tokens.muted)
                .child("Click keys to edit further")
                .child(info)
                .into_any_element()
        };
        div()
            .id("settings-hotkey-editor")
            .absolute()
            .top(px(64.))
            .right(px(28.))
            .w(px(330.))
            .rounded(px(16.))
            .border_1()
            .border_color(if self.hotkey_message.is_some() {
                tokens.danger.opacity(0.65)
            } else if self.hotkey_recording {
                tokens.accent.opacity(0.45)
            } else {
                tokens.line_strong
            })
            .bg(tokens.surface)
            .shadow_2xl()
            .overflow_hidden()
            .occlude()
            .child(
                div()
                    .h(px(132.))
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(14.))
                    .when(self.hotkey_recording, |el| {
                        el.bg(tokens.accent.opacity(0.08))
                    })
                    .child(keys)
                    .child(hint),
            )
            .child(
                div()
                    .h(px(40.))
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .border_t_1()
                    .border_color(tokens.line)
                    .px(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(visual::logo_mark(16., tokens.accent))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(tokens.muted)
                                    .child("ANSA"),
                            ),
                    )
                    .child(
                        div()
                            .id("settings-hotkey-close")
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .text_color(tokens.faint)
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_hotkey_editor(cx);
                            }))
                            .child("Close")
                            .child(crate::design::keycap("Esc", tokens))
                            .child("or")
                            .child(crate::design::keycap("Enter", tokens)),
                    ),
            )
    }

    /// HotkeySettingsRow: ANSA Hotkey row with shortcut keycaps and reset.
    fn hotkey_settings_row(
        &self,
        snapshot: &Snapshot,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tokens = snapshot.tokens;
        let summon_keys: Vec<&str> = snapshot.summon.split('+').collect();
        let reset_label = format!(
            "Reset to default ({})",
            ansa_onboarding::Shortcut::documented_default().display()
        );
        let reset_button = with_shortcut_tooltip(
            div()
                .id("settings-reset-shortcut")
                .size(px(28.))
                .rounded(px(9.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(move |style| style.bg(tokens.raised))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.reset_hotkey(cx);
                }))
                .child(visual::icon(Icon::Refresh, 14., tokens.muted)),
            reset_label,
        );
        setting_row(
            "ANSA Hotkey",
            Some("Global shortcut to open ANSA from any app."),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .id("settings-change-shortcut")
                        .h(px(28.))
                        .px(px(7.))
                        .rounded(px(9.))
                        .border_1()
                        .border_color(tokens.line_strong)
                        .bg(tokens.raised)
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .hover(move |style| style.bg(tokens.hover))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_hotkey_editor(cx);
                        }))
                        .child(crate::design::keycaps(&summon_keys, tokens)),
                )
                .child(reset_button),
            focused,
            tokens,
        )
        .into_any_element()
    }

    fn render_content(&mut self, snapshot: &Snapshot, cx: &mut Context<Self>) -> AnyElement {
        let palette = snapshot.palette;
        let tokens = snapshot.tokens;
        let prefs = &snapshot.prefs;
        let status = &snapshot.status;
        let section = self.section.min(SECTIONS.len() - 1);
        let focus = self.focus;
        let focus_visible = self.focus_visible;

        let sidebar =
            div()
                .w(px(SETTINGS_SIDEBAR_WIDTH))
                .flex_none()
                .h_full()
                .flex()
                .flex_col()
                .border_r_1()
                .border_color(tokens.line)
                .bg(tokens.bg.opacity(0.35))
                .p(px(12.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px(px(4.))
                        .pb(px(12.))
                        .pt(px(2.))
                        .child(
                            icon_control("settings-back", Icon::Back, tokens.faint, palette, cx)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.dismiss(window, cx);
                                })),
                        ),
                )
                .child(div().flex().flex_col().gap(px(2.)).children(
                    SECTIONS.iter().enumerate().map(|(index, (label, _))| {
                        let active = index == section;
                        div()
                            .id(("settings-section", index))
                            .w_full()
                            .h(px(32.))
                            .px(px(12.))
                            .rounded(px(12.))
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .bg(if active {
                                tokens.raised
                            } else {
                                tokens.bg.opacity(0.0)
                            })
                            .hover(move |style| {
                                style.bg(if active {
                                    tokens.raised
                                } else {
                                    tokens.raised.opacity(0.45)
                                })
                            })
                            .when(active, |el| {
                                el.child(
                                    div()
                                        .w(px(2.))
                                        .h(px(14.))
                                        .rounded(px(1.))
                                        .bg(tokens.accent)
                                        .flex_none(),
                                )
                            })
                            .when(!active, |el| el.child(div().w(px(2.)).flex_none()))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(if active {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(if active { tokens.ink } else { tokens.muted })
                                    .child(label.to_string()),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_section(index, window, cx);
                            }))
                    }),
                ))
                .child(div().flex_1())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .px(px(10.))
                        .pt(px(12.))
                        .font_family(visual::SANS)
                        .text_size(px(11.5))
                        .line_height(px(16.))
                        .text_color(tokens.faint)
                        .whitespace_nowrap()
                        .child("Up / Down move · Enter change")
                        .child("Esc close")
                        .child(
                            div()
                                .pt(px(6.))
                                .font_family(visual::MONO)
                                .child(format!("ansa {}", crate::release_version())),
                        ),
                );

        let mut rows: Vec<AnyElement> = Vec::new();
        match section {
            SECTION_GENERAL => {
                let compact = prefs.window_mode == WindowMode::Compact;
                rows.push(
                    setting_row(
                        "Window size",
                        Some("How ANSA opens before anything is typed."),
                        choice_group(
                            tokens,
                            vec![
                                choice_button(
                                    "window-mode-compact",
                                    "Compact",
                                    compact,
                                    tokens,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.focus = 0;
                                        this.apply(PreferenceControl::Compact, cx);
                                    }),
                                ),
                                choice_button(
                                    "window-mode-expanded",
                                    "Expanded",
                                    !compact,
                                    tokens,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.focus = 0;
                                        this.apply(PreferenceControl::Expanded, cx);
                                    }),
                                ),
                            ],
                        ),
                        focus_visible && section == SECTION_GENERAL && focus == 0,
                        tokens,
                    )
                    .into_any_element(),
                );
                rows.push(self.hotkey_settings_row(
                    snapshot,
                    focus_visible && section == SECTION_GENERAL && focus == 1,
                    cx,
                ));
                if let Some((message, is_error)) = self.hotkey_feedback.clone() {
                    rows.push(
                        div()
                            .px(px(8.))
                            .pb(px(8.))
                            .text_size(px(11.5))
                            .line_height(px(16.))
                            .text_color(if is_error {
                                tokens.danger
                            } else {
                                tokens.muted
                            })
                            .child(message)
                            .into_any_element(),
                    );
                }
                rows.push(pref_toggle_row(
                    prefs,
                    PreferenceControl::WindowsKey,
                    SECTION_GENERAL,
                    2,
                    focus_visible && section == SECTION_GENERAL && focus == 2,
                    tokens,
                    cx,
                ));
            }
            SECTION_APPEARANCE => {
                let light = snapshot.light;
                rows.push(
                    setting_row(
                        "Theme",
                        Some("Use the light or dark ANSA palette."),
                        choice_group(
                            tokens,
                            vec![
                                choice_button(
                                    "theme-dark",
                                    "Dark",
                                    !light,
                                    tokens,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.focus = 0;
                                        if this
                                            .launcher
                                            .upgrade()
                                            .is_some_and(|entity| entity.read(cx).light)
                                        {
                                            this.toggle_theme(cx);
                                        }
                                    }),
                                ),
                                choice_button(
                                    "theme-light",
                                    "Light",
                                    light,
                                    tokens,
                                    cx,
                                    cx.listener(|this, _, _, cx| {
                                        this.focus = 0;
                                        if this
                                            .launcher
                                            .upgrade()
                                            .is_some_and(|entity| !entity.read(cx).light)
                                        {
                                            this.toggle_theme(cx);
                                        }
                                    }),
                                ),
                            ],
                        ),
                        focus_visible && section == SECTION_APPEARANCE && focus == 0,
                        tokens,
                    )
                    .into_any_element(),
                );
                let glass = snapshot.glass;
                rows.push(
                    setting_row(
                        "Window background",
                        Some(
                            "Glass blurs whatever is behind ANSA. Solid paints an opaque surface.",
                        ),
                        choice_group(
                            tokens,
                            vec![
                                choice_button(
                                    "background-solid",
                                    "Solid",
                                    !glass,
                                    tokens,
                                    cx,
                                    cx.listener(|this, _, window, cx| {
                                        this.focus = 1;
                                        if this
                                            .launcher
                                            .upgrade()
                                            .is_some_and(|entity| entity.read(cx).glass)
                                        {
                                            this.toggle_glass(window, cx);
                                        }
                                    }),
                                ),
                                choice_button(
                                    "background-glass",
                                    "Glass",
                                    glass,
                                    tokens,
                                    cx,
                                    cx.listener(|this, _, window, cx| {
                                        this.focus = 1;
                                        if this
                                            .launcher
                                            .upgrade()
                                            .is_some_and(|entity| !entity.read(cx).glass)
                                        {
                                            this.toggle_glass(window, cx);
                                        }
                                    }),
                                ),
                            ],
                        ),
                        focus_visible && section == SECTION_APPEARANCE && focus == 1,
                        tokens,
                    )
                    .into_any_element(),
                );
                rows.push(
                    setting_row(
                        "Current appearance",
                        None,
                        div()
                            .text_size(px(12.5))
                            .text_color(tokens.muted)
                            .child(status.appearance.clone()),
                        false,
                        tokens,
                    )
                    .into_any_element(),
                );
                if let Some(notice) = snapshot.appearance_notice.as_ref() {
                    rows.push(
                        div()
                            .mt(px(12.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(tokens.line)
                            .bg(tokens.surface)
                            .px(px(12.))
                            .py(px(8.))
                            .text_size(px(12.))
                            .text_color(tokens.danger)
                            .child(format!("Glass unavailable: {notice}"))
                            .into_any_element(),
                    );
                }
            }
            SECTION_HOME => {
                for (index, control) in HOME_CONTROLS.iter().copied().enumerate() {
                    rows.push(pref_toggle_row(
                        prefs,
                        control,
                        SECTION_HOME,
                        index,
                        focus_visible && section == SECTION_HOME && focus == index,
                        tokens,
                        cx,
                    ));
                }
            }
            SECTION_QUICK_BAR => {
                for (index, control) in QUICK_BAR_CONTROLS.iter().copied().enumerate() {
                    rows.push(pref_toggle_row(
                        prefs,
                        control,
                        SECTION_QUICK_BAR,
                        index,
                        focus_visible && section == SECTION_QUICK_BAR && focus == index,
                        tokens,
                        cx,
                    ));
                }
            }
            SECTION_BEHAVIOR => {
                rows.push(pref_toggle_row(
                    prefs,
                    PreferenceControl::Usage,
                    SECTION_BEHAVIOR,
                    0,
                    focus_visible && section == SECTION_BEHAVIOR && focus == 0,
                    tokens,
                    cx,
                ));
                let reset_index = 1;
                let (label, value) = PreferenceControl::Reset.text(prefs);
                rows.push(
                    setting_row(
                        label,
                        Some("How long after dismissing ANSA the next summon starts fresh."),
                        choice_group(
                            tokens,
                            vec![link_button(
                                "setting-reset-cycle",
                                value,
                                tokens,
                                cx,
                                cx.listener(move |this, _, _, cx| {
                                    this.focus = reset_index;
                                    this.apply(PreferenceControl::Reset, cx);
                                }),
                            )],
                        ),
                        focus_visible && section == SECTION_BEHAVIOR && focus == reset_index,
                        tokens,
                    )
                    .into_any_element(),
                );
            }
            SECTION_INTEGRATION => {
                for (label, hint, value) in [
                    (
                        "Applications",
                        "Applications discovered on this PC.",
                        &status.applications,
                    ),
                    ("Summon", "Global activation shortcut.", &status.summon),
                    (
                        "Appearance",
                        "Active theme and background.",
                        &status.appearance,
                    ),
                    (
                        "Vault",
                        "How clipboard history secrets are sealed.",
                        &status.vault,
                    ),
                    ("Storage", "Local database and history.", &status.storage),
                ] {
                    rows.push(
                        setting_row(
                            label,
                            Some(hint),
                            div()
                                .max_w(px(330.))
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(tokens.muted)
                                .child(value.clone()),
                            false,
                            tokens,
                        )
                        .into_any_element(),
                    );
                }
            }
            SECTION_MAINTENANCE => {
                for (position, control) in MAINTENANCE_CONTROLS.iter().copied().enumerate() {
                    let (label, value) = control.text(prefs);
                    let hint = match control {
                        PreferenceControl::ClearUsage => {
                            "Forget learned rankings and return to the catalog order."
                        }
                        PreferenceControl::RemoveMissing => {
                            "Drop Favorites whose applications are no longer installed."
                        }
                        _ => "",
                    };
                    rows.push(
                        setting_row(
                            label,
                            Some(hint),
                            link_button(
                                ("setting-link", position),
                                value,
                                tokens,
                                cx,
                                cx.listener(move |this, _, _, cx| {
                                    this.focus = position;
                                    this.apply(control, cx);
                                }),
                            ),
                            focus_visible && section == SECTION_MAINTENANCE && focus == position,
                            tokens,
                        )
                        .into_any_element(),
                    );
                }
            }
            _ => {}
        }

        let title = SECTIONS[section].0;
        let content = div()
            .id("settings-content")
            .flex_1()
            .min_w(px(0.))
            .min_h_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .px(px(24.))
            .py(px(24.))
            .child(
                div()
                    .id("settings-title")
                    .font_family(visual::SANS)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(28.))
                    .line_height(px(34.))
                    .text_color(tokens.ink)
                    .child(title),
            )
            .child(div().mt(px(18.)).flex().flex_col().children(rows));

        div()
            .size_full()
            .flex()
            .child(sidebar)
            .child(content)
            .into_any_element()
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(snapshot) = self.snapshot(cx) else {
            let palette = Palette::for_window(false, false);
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(palette.theme.background)
                .text_color(palette.theme.muted_text)
                .child("Settings are unavailable because the main ANSA window has closed.")
                .into_any_element();
        };
        let palette = snapshot.palette;
        let tokens = snapshot.tokens;
        let theme = palette.theme;
        let glass = snapshot.glass;
        #[cfg(windows)]
        if let Some(hwnd) = crate::shell::native_handle(window)
            && self.applied_icon_light != Some(snapshot.light)
            && ansa_platform_windows::set_app_icon(hwnd, snapshot.light).is_ok()
        {
            self.applied_icon_light = Some(snapshot.light);
        }
        let body = self.render_content(&snapshot, cx);
        let editor = self
            .hotkey_editor_open
            .then(|| self.shortcut_recorder_popover(&snapshot, cx));
        let backdrop = self.hotkey_editor_open.then(|| {
            div()
                .id("settings-hotkey-backdrop")
                .absolute()
                .top(px(38.))
                .left(px(0.))
                .right(px(0.))
                .bottom(px(0.))
                .occlude()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        if this.hotkey_editor_open {
                            this.cancel_hotkey_editor(cx);
                        }
                    }),
                )
        });
        let titlebar = settings_titlebar(tokens, window.is_maximized());
        div()
            .relative()
            .key_context("SettingsWindow")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.window_background(glass))
            .text_color(tokens.ink)
            .font_family(visual::SANS)
            .text_size(px(14.))
            .line_height(px(21.))
            .on_action(cx.listener(|this, _: &SettingsNext, _, cx| {
                this.move_selection(1, cx);
            }))
            .on_action(cx.listener(|this, _: &SettingsPrevious, _, cx| {
                this.move_selection(-1, cx);
            }))
            .on_action(cx.listener(|this, _: &SettingsActivate, window, cx| {
                this.activate_focused(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SettingsBack, window, cx| {
                this.dismiss(window, cx);
            }))
            .child(titlebar)
            .child(div().w_full().flex_1().min_h_0().child(body))
            .when_some(backdrop, |el, backdrop| el.child(backdrop))
            .when_some(editor, |el, editor| el.child(editor))
            .into_any_element()
    }
}

fn settings_titlebar(tokens: Tokens, maximized: bool) -> Div {
    let drag = div()
        .id("settings-titlebar-drag")
        .flex_1()
        .h_full()
        .min_w_0()
        .flex()
        .items_center()
        .pl(px(16.))
        .window_control_area(WindowControlArea::Drag)
        .child(
            div()
                .font_family(visual::SANS)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(tokens.muted)
                .child("ansa settings"),
        );
    let controls = div()
        .flex()
        .items_center()
        .h_full()
        .flex_none()
        .child(titlebar_button(
            "settings-titlebar-min",
            WindowControlArea::Min,
            Icon::WindowMinimize,
            false,
            tokens,
        ))
        .child(titlebar_button(
            "settings-titlebar-max",
            WindowControlArea::Max,
            if maximized {
                Icon::WindowRestore
            } else {
                Icon::WindowMaximize
            },
            false,
            tokens,
        ))
        .child(titlebar_button(
            "settings-titlebar-close",
            WindowControlArea::Close,
            Icon::WindowClose,
            true,
            tokens,
        ));
    div()
        .h(px(38.))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .border_b_1()
        .border_color(tokens.line)
        .bg(tokens.bg.opacity(0.25))
        .child(drag)
        .child(controls)
}

fn titlebar_button(
    id: &'static str,
    area: WindowControlArea,
    glyph: Icon,
    close: bool,
    tokens: Tokens,
) -> Stateful<Div> {
    let hover_bg = if close { tokens.danger } else { tokens.hover };
    div()
        .id(id)
        .w(px(44.))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .window_control_area(area)
        .hover(move |style| style.bg(hover_bg))
        .child(visual::icon(glyph, 14., tokens.muted))
}

impl Drop for SettingsWindow {
    fn drop(&mut self) {
        crate::recorder::stop();
    }
}

fn modifier_preview_labels(mask: u8) -> Vec<&'static str> {
    let mut labels = Vec::with_capacity(4);
    if mask & 1 != 0 {
        labels.push("Ctrl");
    }
    if mask & 2 != 0 {
        labels.push("Alt");
    }
    if mask & 4 != 0 {
        labels.push("Shift");
    }
    if mask & 8 != 0 {
        labels.push("Win");
    }
    labels
}

fn with_shortcut_tooltip(
    mut element: Stateful<Div>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    let label = label.into();
    <Stateful<Div> as gpui::InteractiveElement>::interactivity(&mut element).tooltip(
        move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(window, cx)
        },
    );
    element
}

fn normalized_modifier(label: &str) -> Option<&'static str> {
    match label.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some("Ctrl"),
        "alt" | "opt" | "option" => Some("Alt"),
        "shift" => Some("Shift"),
        "win" | "super" | "meta" | "cmd" | "command" => Some("Super"),
        _ => None,
    }
}

fn toggle_hotkey_modifier(current: &str, clicked: &str) -> Option<String> {
    let clicked = normalized_modifier(clicked)?;
    let mut parts: Vec<&str> = current.split('+').collect();
    let key = parts.pop()?;
    let mut modifiers: Vec<&'static str> = parts
        .iter()
        .filter_map(|part| normalized_modifier(part))
        .collect();
    if let Some(index) = modifiers.iter().position(|label| *label == clicked) {
        if modifiers.len() <= 1 {
            return None;
        }
        modifiers.remove(index);
    } else {
        modifiers.push(clicked);
    }
    let order = ["Ctrl", "Alt", "Shift", "Super"];
    modifiers.sort_by_key(|label| order.iter().position(|item| item == label).unwrap_or(4));
    modifiers.dedup();
    let canonical = format!("{}+{}", modifiers.join("+"), key);
    let binding = ansa_platform_api::hotkey::HotkeyBinding::parse(&canonical).ok()?;
    Some(binding.display(ansa_platform_api::host_lifecycle::HostBackend::current()))
}

fn pref_is_on(prefs: &LauncherPreferences, control: PreferenceControl) -> bool {
    match control {
        PreferenceControl::Strip => prefs.compact_favorites,
        PreferenceControl::Navigation => prefs.expand_on_navigation,
        PreferenceControl::Favorites => prefs.show_favorites,
        PreferenceControl::Suggestions => prefs.show_suggestions,
        PreferenceControl::Commands => prefs.show_commands,
        PreferenceControl::Runs => prefs.show_active_runs,
        PreferenceControl::QuickBar => prefs.quick_bar,
        PreferenceControl::QuickClipboard => prefs.quick_bar_clipboard,
        PreferenceControl::QuickCalculator => prefs.quick_bar_calculator,
        PreferenceControl::QuickSnippets => prefs.quick_bar_snippets,
        PreferenceControl::QuickScripts => prefs.quick_bar_scripts,
        PreferenceControl::QuickWindows => prefs.quick_bar_windows,
        PreferenceControl::Usage => prefs.learn_usage,
        PreferenceControl::WindowsKey => prefs.bare_win,
        _ => false,
    }
}

fn pref_toggle_row(
    prefs: &LauncherPreferences,
    control: PreferenceControl,
    section: usize,
    row: usize,
    focused: bool,
    tokens: Tokens,
    cx: &mut Context<SettingsWindow>,
) -> AnyElement {
    let (label, _) = control.text(prefs);
    let hint = match control {
        PreferenceControl::Strip => "Show a compact favorites row when ANSA is collapsed.",
        PreferenceControl::Favorites => "Show the Favorites section on Home.",
        PreferenceControl::Suggestions => "Show suggestions learned from how you use ANSA.",
        PreferenceControl::Commands => "Show the curated Commands section on Home.",
        PreferenceControl::Runs => "Show a running script at the top of Home.",
        PreferenceControl::QuickBar => "Show the quick access bar below the search field.",
        PreferenceControl::QuickClipboard => "Show Clipboard in the quick access bar.",
        PreferenceControl::QuickCalculator => "Show Calculator in the quick access bar.",
        PreferenceControl::QuickSnippets => "Show Snippets in the quick access bar.",
        PreferenceControl::QuickScripts => "Show Scripts in the quick access bar.",
        PreferenceControl::QuickWindows => "Show Windows in the quick access bar.",
        PreferenceControl::Navigation => "Down Arrow from the compact field opens Home.",
        PreferenceControl::Usage => "Learn from usage to rank frequently used commands higher.",
        PreferenceControl::WindowsKey => "A single tap of the Windows key opens ANSA.",
        _ => "",
    };
    setting_row(
        label,
        (!hint.is_empty()).then_some(hint),
        toggle_control(
            (
                "setting-toggle",
                SETTINGS.iter().position(|c| *c == control).unwrap_or(row),
            ),
            pref_is_on(prefs, control),
            tokens,
            cx,
            cx.listener(move |this, _, _, cx| {
                this.focus = row;
                let _ = section;
                this.apply(control, cx);
            }),
        ),
        focused,
        tokens,
    )
    .into_any_element()
}

fn setting_row(
    label: &str,
    hint: Option<&str>,
    right: impl IntoElement,
    focused: bool,
    tokens: Tokens,
) -> Div {
    div()
        .w_full()
        .min_h(px(56.))
        .flex()
        .items_center()
        .gap(px(24.))
        .px(px(8.))
        .py(px(12.))
        .rounded(px(12.))
        .border_b_1()
        .border_color(tokens.line)
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(13.5))
                        .line_height(px(19.))
                        .text_color(tokens.ink)
                        .child(label.to_owned()),
                )
                .when_some(hint, |el, hint| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(17.))
                            .text_color(tokens.faint)
                            .child(hint.to_owned()),
                    )
                }),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(12.))
                .when(focused, |el| {
                    el.rounded(px(10.))
                        .border_1()
                        .border_color(tokens.accent.opacity(0.75))
                        .p(px(3.))
                })
                .child(right),
        )
}

fn choice_group(tokens: Tokens, options: Vec<Button>) -> Div {
    let _ = tokens;
    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .rounded(px(12.))
        .bg(tokens.raised)
        .p(px(2.))
        .children(options)
}

fn choice_button(
    id: impl Into<ElementId>,
    label: &'static str,
    active: bool,
    tokens: Tokens,
    cx: &App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    let bg = if active {
        tokens.accent
    } else {
        tokens.bg.opacity(0.0)
    };
    let fg = if active {
        tokens.on_accent
    } else {
        tokens.muted
    };
    let hover_bg = if active {
        tokens.accent_strong
    } else {
        tokens.raised
    };
    let hover_fg = if active { tokens.on_accent } else { tokens.ink };
    let active_bg = if active {
        tokens.accent_strong
    } else {
        tokens.raised
    };
    let variant = ButtonCustomVariant::new(cx)
        .color(bg)
        .foreground(fg)
        .hover(hover_bg)
        .hover_foreground(hover_fg)
        .active(active_bg)
        .shadow(false);
    Button::new(id)
        .custom(variant)
        .h(px(26.))
        .px(px(12.))
        .rounded(px(10.))
        .bg(bg)
        .text_color(fg)
        .text_size(px(12.))
        .cursor_pointer()
        .focus_ring(false)
        .tab_stop(false)
        .on_click(on_click)
        .child(label)
}

fn link_button(
    id: impl Into<ElementId>,
    label: impl Into<String>,
    tokens: Tokens,
    cx: &App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    let variant = ButtonCustomVariant::new(cx)
        .color(tokens.bg.opacity(0.0))
        .foreground(tokens.ink)
        .hover(tokens.bg.opacity(0.0))
        .hover_foreground(tokens.accent_strong)
        .active(tokens.bg.opacity(0.0))
        .shadow(false);
    Button::new(id)
        .custom(variant)
        .h(px(26.))
        .px(px(4.))
        .rounded(px(6.))
        .bg(tokens.bg.opacity(0.0))
        .text_color(tokens.ink)
        .text_size(px(12.5))
        .cursor_pointer()
        .focus_ring(false)
        .tab_stop(false)
        .on_click(on_click)
        .child(
            div()
                .border_b_1()
                .border_color(tokens.line_strong)
                .pb(px(1.))
                .child(label.into()),
        )
}

fn toggle_control(
    id: impl Into<ElementId>,
    on: bool,
    tokens: Tokens,
    cx: &App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let _ = cx;
    div()
        .id(id)
        .h(px(20.))
        .w(px(36.))
        .flex_none()
        .relative()
        .rounded_full()
        .cursor_pointer()
        .bg(if on {
            tokens.accent
        } else {
            tokens.line_strong
        })
        .hover(|style| style.opacity(0.9))
        .on_click(on_click)
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(px(if on { 18. } else { 2. }))
                .size(px(16.))
                .rounded_full()
                .bg(if on { tokens.on_accent } else { tokens.muted }),
        )
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_keycaps_toggle_without_dropping_the_only_modifier() {
        assert_eq!(
            toggle_hotkey_modifier("Ctrl+Space", "Alt").as_deref(),
            Some("Ctrl+Alt+Space")
        );
        assert_eq!(
            toggle_hotkey_modifier("Ctrl+Alt+Space", "Ctrl").as_deref(),
            Some("Alt+Space")
        );
        assert_eq!(toggle_hotkey_modifier("Ctrl+Space", "Ctrl"), None);
        assert_eq!(toggle_hotkey_modifier("Ctrl+Space", "Space"), None);
        assert_eq!(
            toggle_hotkey_modifier("Alt+K", "Control").as_deref(),
            Some("Ctrl+Alt+K")
        );
    }
}
