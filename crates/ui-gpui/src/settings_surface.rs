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
    Stateful, WeakEntity, Window, WindowBackgroundAppearance, WindowControlArea, div, px,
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

    fn open_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.update_launcher(cx, |launcher, cx| {
            launcher.prepare_setup(cx);
        });
        window.remove_window();
    }

    fn select_section(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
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
                1 => self.open_setup(window, cx),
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
                                .on_click(cx.listener(|_, _, window, _| {
                                    window.remove_window();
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
                let summon_keys: Vec<&str> = snapshot.summon.split('+').collect();
                rows.push(
                    setting_row(
                        "Open ANSA",
                        Some("From any app with the global shortcut."),
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(crate::design::keycaps(&summon_keys, tokens))
                            .child(link_button(
                                "settings-change-shortcut",
                                "Change",
                                tokens,
                                cx,
                                cx.listener(|this, _, window, cx| {
                                    this.open_setup(window, cx);
                                }),
                            )),
                        focus_visible && section == SECTION_GENERAL && focus == 1,
                        tokens,
                    )
                    .into_any_element(),
                );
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
        let body = self.render_content(&snapshot, cx);
        let titlebar = settings_titlebar(tokens, window.is_maximized());
        div()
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
                let _ = this;
                window.remove_window();
                cx.notify();
            }))
            .child(titlebar)
            .child(div().w_full().flex_1().min_h_0().child(body))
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
                .child("Settings"),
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
