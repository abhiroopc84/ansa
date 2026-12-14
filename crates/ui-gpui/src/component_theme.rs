//! Bridges Ansa's Oxocarbon palette into the GPUI Kit component theme.
//!
//! The launcher keeps painting its own rounded panel, shadow and glass tint.
//! Component backgrounds stay transparent where they sit on that panel, while
//! every control (buttons, inputs, lists, keycaps, alerts) reads the same
//! colors, radii and Geist typography as the rest of the shell.

use gpui::{App, px};
use gpui_kit::component::{Theme as ComponentTheme, ThemeMode};

use crate::visual::{MONO, Palette, SANS};

/// Install the GPUI Kit runtime once per application.
pub(crate) fn ensure(cx: &mut App) {
    if !cx.has_global::<ComponentTheme>() {
        gpui_kit::init(cx);
    }
}

/// Apply Ansa's dark/light palette to the GPUI Kit component theme.
pub(crate) fn sync(cx: &mut App, light: bool, glass: bool) {
    ensure(cx);
    ComponentTheme::change(
        if light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    let palette = Palette::for_window(light, glass);
    let theme = palette.theme;
    let transparent = theme.background.opacity(0.0);
    let raised = theme.surface_raised;
    let hover = palette.hover;
    let danger = theme.danger;
    ComponentTheme::update(cx, |t| {
        // The launcher paints its own glass-aware rounded panel; the root
        // surface must not cover the backdrop or the rounded corners.
        t.background = transparent;
        t.foreground = theme.text;
        t.border = theme.border;
        t.input = theme.border;
        t.ring = theme.accent;
        t.caret = theme.text;
        t.selection = theme.selection;
        t.muted = theme.surface;
        t.muted_foreground = theme.muted_text;
        t.accent = hover;
        t.accent_foreground = theme.text;
        t.primary = theme.accent;
        t.primary_foreground = theme.background;
        t.primary_hover = theme.accent_strong;
        t.primary_active = theme.accent_strong;
        t.secondary = theme.surface;
        t.secondary_foreground = theme.text;
        t.secondary_hover = hover;
        t.secondary_active = raised;
        t.danger = danger;
        t.danger_foreground = theme.background;
        t.danger_hover = danger.opacity(0.85);
        t.danger_active = danger.opacity(0.75);
        t.info = theme.surface;
        t.info_foreground = theme.text;
        t.info_hover = hover;
        t.info_active = raised;
        t.success = theme.surface;
        t.success_foreground = theme.text;
        t.success_hover = hover;
        t.success_active = raised;
        t.warning = raised;
        t.warning_foreground = theme.text;
        t.warning_hover = hover;
        t.warning_active = theme.border;
        t.popover = theme.surface;
        t.popover_foreground = theme.text;
        t.group_box = theme.surface;
        t.group_box_foreground = theme.text;
        t.colors.list = transparent;
        t.list_hover = hover;
        t.list_active = raised;
        t.list_active_border = theme.border;
        t.list_even = transparent;
        t.list_head = transparent;
        t.list_highlight_foreground = theme.text;
        t.button = transparent;
        t.button_foreground = theme.muted_text;
        t.button_hover = hover;
        t.button_active = raised;
        t.button_primary = theme.accent;
        t.button_primary_foreground = theme.background;
        t.button_primary_hover = theme.accent_strong;
        t.button_primary_active = theme.accent_strong;
        t.button_secondary = theme.surface;
        t.button_secondary_foreground = theme.text;
        t.button_secondary_hover = hover;
        t.button_secondary_active = raised;
        t.button_danger = danger;
        t.button_danger_foreground = theme.background;
        t.button_danger_hover = danger.opacity(0.85);
        t.button_danger_active = danger.opacity(0.75);
        t.button_info = theme.surface;
        t.button_info_foreground = theme.text;
        t.button_info_hover = hover;
        t.button_info_active = raised;
        t.button_success = theme.surface;
        t.button_success_foreground = theme.text;
        t.button_success_hover = hover;
        t.button_success_active = raised;
        t.button_warning = raised;
        t.button_warning_foreground = theme.text;
        t.button_warning_hover = hover;
        t.button_warning_active = theme.border;
        t.tab = transparent;
        t.tab_active = raised;
        t.tab_active_foreground = theme.text;
        t.tab_foreground = theme.muted_text;
        t.tab_bar = transparent;
        t.tab_bar_segmented = raised;
        t.table = transparent;
        t.table_active = raised;
        t.table_active_border = theme.border;
        t.table_even = transparent;
        t.table_head = theme.surface;
        t.table_head_foreground = theme.muted_text;
        t.table_foot = theme.surface;
        t.table_foot_foreground = theme.muted_text;
        t.table_hover = hover;
        t.table_row_border = theme.border;
        t.switch = theme.border;
        t.switch_thumb = theme.text;
        t.slider_bar = theme.accent;
        t.slider_thumb = theme.background;
        t.progress_bar = theme.accent;
        t.scrollbar = transparent;
        t.scrollbar_thumb = palette.scrollbar;
        t.scrollbar_thumb_hover = theme.text.opacity(0.35);
        t.skeleton = raised;
        t.overlay = gpui::black().opacity(0.45);
        t.window_border = theme.border;
        t.title_bar = theme.surface;
        t.title_bar_border = theme.border;
        t.status_bar = theme.surface;
        t.status_bar_border = theme.border;
        t.link = theme.text;
        t.link_active = theme.text;
        t.link_hover = theme.text;
        t.description_list_label = theme.surface;
        t.description_list_label_foreground = theme.text;
        t.sidebar = theme.surface;
        t.sidebar_accent = hover;
        t.sidebar_accent_foreground = theme.text;
        t.sidebar_border = theme.border;
        t.sidebar_foreground = theme.text;
        t.sidebar_primary = theme.accent;
        t.sidebar_primary_foreground = theme.background;
        t.chart_1 = theme.text;
        t.chart_2 = theme.muted_text;
        t.chart_3 = theme.border;
        t.chart_4 = theme.surface_raised;
        t.chart_5 = theme.surface;
        t.chart_bullish = theme.text;
        t.chart_bearish = danger;
        t.chart_grid = theme.border;
        t.drag_border = theme.accent;
        t.drop_target = hover;
        t.accordion = theme.surface;
        t.radius = px(6.);
        t.radius_lg = px(8.);
        t.window_radius = px(0.);
        t.shadow = false;
        t.focus_ring = false;
        t.font_family = SANS.into();
        t.mono_font_family = MONO.into();
        // Keep the 16px rem base so existing rem-based text sizes match.
        t.font_size = px(16.);
        t.mono_font_size = px(13.);
    });
}
