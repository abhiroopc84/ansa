//! Shared visual language for the modernized ANSA surfaces.
//!
//! The tokens here are derived from ANSA's existing Oxocarbon `Palette` so
//! light/dark themes and glass mode stay authoritative. The React reference
//! supplies hierarchy, spacing, radii and interaction states; ANSA supplies
//! every colour.

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, FontWeight, Hsla, IntoElement, Window,
    div, prelude::*, px,
};
use gpui_kit::component::FocusableExt as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;

use crate::visual::{self, Icon, MONO, Palette, icon};

/// Horizontal window width. Matches the 860 px reference panel.
pub(crate) const WIDTH: f32 = 860.;
/// Search / breadcrumb header height.
pub(crate) const HEADER_HEIGHT: f32 = 54.;
/// Scope bar height.
pub(crate) const QUICKBAR_HEIGHT: f32 = 38.;
/// Results + preview region height.
pub(crate) const CONTENT_HEIGHT: f32 = 440.;
/// Footer hint bar height.
pub(crate) const FOOTER_HEIGHT: f32 = 40.;
/// Form header + body + footer height.
pub(crate) const FORM_HEIGHT: f32 = 582.;
/// Form footer height.
pub(crate) const FORM_FOOTER_HEIGHT: f32 = 48.;
/// Split-list width ratio (5fr of 11fr).
pub(crate) const LIST_RATIO: f32 = 5. / 11.;

/// Semantic colours derived from ANSA's active palette.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tokens {
    /// Window/page background.
    pub(crate) bg: Hsla,
    /// Raised panels and cards.
    pub(crate) surface: Hsla,
    /// Selected rows, secondary buttons and keycaps.
    pub(crate) raised: Hsla,
    /// Hairline borders and separators.
    pub(crate) line: Hsla,
    /// Stronger borders for inputs, keycaps and focus affordances.
    pub(crate) line_strong: Hsla,
    /// Primary text.
    pub(crate) ink: Hsla,
    /// Secondary text.
    pub(crate) muted: Hsla,
    /// Tertiary labels, hints and placeholders.
    pub(crate) faint: Hsla,
    /// Monotone accent used for filled controls and active affordances.
    pub(crate) accent: Hsla,
    /// Stronger accent for hover/active states.
    pub(crate) accent_strong: Hsla,
    /// Text painted on top of accent fills.
    pub(crate) on_accent: Hsla,
    /// Translucent accent wash behind keywords and selections.
    pub(crate) accent_soft: Hsla,
    /// Neutral icon tile background.
    pub(crate) tile: Hsla,
    /// Input field background.
    pub(crate) field: Hsla,
    /// Destructive and error states, used only where already present.
    pub(crate) danger: Hsla,
    /// Hover wash for inactive controls.
    pub(crate) hover: Hsla,
}

impl Tokens {
    pub(crate) fn new(palette: Palette) -> Self {
        let theme = palette.theme;
        Self {
            bg: theme.background,
            surface: theme.surface,
            raised: palette.hover,
            line: palette.line,
            line_strong: theme.text.opacity(0.24),
            ink: theme.text,
            muted: theme.muted_text,
            faint: palette.subtle.opacity(0.82),
            accent: theme.accent,
            accent_strong: theme.accent_strong,
            on_accent: theme.background,
            accent_soft: theme.accent.opacity(0.12),
            tile: theme.surface,
            field: palette.field,
            danger: theme.danger,
            hover: palette.hover,
        }
    }
}

/// Small monospace keycap, matching the reference's inline shortcut hints.
pub(crate) fn keycap(label: impl Into<String>, tokens: Tokens) -> AnyElement {
    Kbd::label(label.into())
        .flex()
        .items_center()
        .justify_center()
        .h(px(20.))
        .min_w(px(20.))
        .px(px(4.))
        .py(px(0.))
        .rounded(px(6.))
        .border_1()
        .border_color(tokens.line_strong)
        .bg(tokens.raised)
        .font_family(MONO)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(11.))
        .line_height(px(13.))
        .text_color(tokens.muted)
        .into_any_element()
}

pub(crate) fn keycaps(labels: &[&str], tokens: Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(3.))
        .flex_none()
        .children(labels.iter().map(|label| keycap(*label, tokens)))
}

/// Group heading shown above result or list groups.
pub(crate) fn group_label(text: impl Into<String>, tokens: Tokens) -> Div {
    div()
        .px(px(12.))
        .pb(px(4.))
        .pt(px(8.))
        .text_size(px(11.5))
        .line_height(px(15.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tokens.faint)
        .child(text.into())
}

/// A rounded square artwork tile (28 px in list rows, 56 px in previews).
pub(crate) fn tile_box(glyph: Icon, size: f32, tokens: Tokens) -> Div {
    let glyph_size = (size * 0.56).clamp(12., 24.);
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px((size * 0.32).clamp(8., 16.)))
        .bg(tokens.tile)
        .child(visual::CenteredTileIcon {
            glyph,
            tile_size: size,
            glyph_size,
            color: tokens.ink,
        })
}

/// The reference's primary/secondary action tile used in the 2x2 action grid.
#[allow(clippy::too_many_arguments)]
pub(crate) fn action_button(
    id: impl Into<ElementId>,
    index: usize,
    label: impl Into<String>,
    glyph: Icon,
    primary: bool,
    danger: bool,
    tokens: Tokens,
    cx: &App,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    let fg = if danger && !primary {
        tokens.danger
    } else if primary {
        tokens.on_accent
    } else {
        tokens.ink
    };
    let bg = if primary {
        tokens.accent
    } else {
        tokens.raised
    };
    let hover = if primary {
        tokens.accent_strong
    } else {
        tokens.line
    };
    let active = if primary {
        tokens.accent_strong
    } else {
        tokens.hover
    };
    let variant = ButtonCustomVariant::new(cx)
        .color(bg)
        .foreground(fg)
        .hover(hover)
        .hover_foreground(fg)
        .active(active)
        .shadow(false);
    Button::new(id)
        .custom(variant)
        .w_full()
        .h(px(36.))
        .px(px(10.))
        .py(px(6.))
        .rounded(px(12.))
        .border_0()
        .bg(bg)
        .text_color(fg)
        .cursor_pointer()
        .focus_ring(false)
        .tab_stop(false)
        .on_click(on_click)
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    div()
                        .size(px(20.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(if primary {
                            tokens.on_accent.opacity(0.16)
                        } else {
                            tokens.bg
                        })
                        .font_family(crate::visual::LOGO)
                        .text_size(px(15.))
                        .line_height(px(15.))
                        .text_color(if primary {
                            tokens.on_accent
                        } else {
                            tokens.muted
                        })
                        .child((index + 1).to_string()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(13.))
                        .line_height(px(18.))
                        .child(label.into()),
                )
                .child(icon(glyph, 15., fg)),
        )
}

/// Container for the action grid with an explicit border colour from the theme.
/// Retained for the feature surfaces that still assemble action descriptors.
/// Their actions button now lives in the window footer.
pub(crate) fn action_area(
    _tokens: Tokens,
    _buttons: Vec<Button>,
    _cx: &mut Context<crate::Launcher>,
) -> Div {
    div()
}

/// Compact all-actions affordance for the footer.
pub(crate) fn footer_actions_button(tokens: Tokens, cx: &mut Context<crate::Launcher>) -> Button {
    let variant = ButtonCustomVariant::new(cx)
        .color(tokens.bg.opacity(0.0))
        .foreground(tokens.muted)
        .hover(tokens.raised)
        .hover_foreground(tokens.ink)
        .active(tokens.hover)
        .shadow(false);
    Button::new("footer-actions")
        .custom(variant)
        .h(px(24.))
        .px(px(8.))
        .rounded(px(8.))
        .bg(tokens.bg.opacity(0.0))
        .text_color(tokens.muted)
        .focus_ring(false)
        .tab_stop(false)
        .on_click(cx.listener(|this, _, window, cx| {
            this.toggle_actions(window, cx);
        }))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(icon(Icon::Layers, 13., tokens.muted))
                .child(
                    div()
                        .text_size(px(11.5))
                        .line_height(px(16.))
                        .child("Actions"),
                ),
        )
}

/// Shared left-list / right-preview split with a hairline divider.
pub(crate) fn split_layout(list: impl IntoElement, right: impl IntoElement, divider: Hsla) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .child(
            div()
                .w(gpui::relative(LIST_RATIO))
                .flex_none()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .border_r_1()
                .border_color(divider)
                .child(list),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .child(right),
        )
}

/// Shared right-hand column: scrollable preview above the action grid.
pub(crate) fn preview_column(preview: impl IntoElement, actions: Option<Div>) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .child(preview),
        )
        .children(actions)
}

/// Empty-state body used across the split screens.
pub(crate) fn empty_message(
    title: impl Into<String>,
    hint: impl Into<String>,
    tokens: Tokens,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(24.))
        .text_center()
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(tokens.ink)
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(300.))
                .text_size(px(12.5))
                .line_height(px(19.))
                .text_color(tokens.muted)
                .child(hint.into()),
        )
}
