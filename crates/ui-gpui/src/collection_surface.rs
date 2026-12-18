//! Shared launcher components for the Snippets and Scripts collections.

use crate::design::{Tokens, tile_box};
use crate::visual::{Icon, Palette, icon};
use crate::*;
use gpui::{AnyElement, App, ClickEvent, Div, IntoElement, RenderOnce, Stateful, Window, px};
use gpui_kit::component::FocusableExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::list::ListItem;

/// Shared list pane for the split collection screens.
pub(crate) fn list(
    id: &'static str,
    scroll: &gpui::ScrollHandle,
    rows: impl IntoIterator<Item = AnyElement>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .track_scroll(scroll)
        .py(px(8.))
        .children(rows)
}

/// Fluent builder for the collection list rows.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub(crate) struct FeatureRow {
    id: SharedString,
    leading: AnyElement,
    title: String,
    subtitle: String,
    trailing: Vec<AnyElement>,
    selected: bool,
    palette: Palette,
    on_click: Option<ClickHandler>,
}

pub(crate) fn feature_row(
    id: impl Into<SharedString>,
    selected: bool,
    leading: impl IntoElement,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    palette: Palette,
) -> FeatureRow {
    FeatureRow {
        id: id.into(),
        leading: leading.into_any_element(),
        title: title.into(),
        subtitle: subtitle.into(),
        trailing: Vec::new(),
        selected,
        palette,
        on_click: None,
    }
}

impl FeatureRow {
    pub(crate) fn trailing(mut self, child: impl IntoElement) -> Self {
        self.trailing.push(child.into_any_element());
        self
    }

    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for FeatureRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self {
            id,
            leading,
            title,
            subtitle,
            trailing,
            selected,
            palette,
            on_click,
        } = self;
        let tokens = Tokens::new(palette);
        let mut item = ListItem::new(id)
            .selected(selected)
            .h(px(50.))
            .w_full()
            .px(px(12.))
            .py(px(0.))
            .rounded(px(12.))
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(leading)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .line_height(px(19.))
                                    .text_color(tokens.ink)
                                    .child(title),
                            )
                            .when(!subtitle.is_empty(), |el| {
                                el.child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .text_color(tokens.faint)
                                        .child(subtitle),
                                )
                            }),
                    )
                    .children(trailing),
            );
        if let Some(handler) = on_click {
            item = item.on_click(move |event, window, cx| handler(event, window, cx));
        }
        div()
            .relative()
            .w_full()
            .px(px(8.))
            .when(selected, |el| {
                el.child(
                    div()
                        .absolute()
                        .left(px(8.))
                        .top(px(13.))
                        .bottom(px(13.))
                        .w(px(2.))
                        .rounded(px(1.))
                        .bg(tokens.accent),
                )
            })
            .child(item)
    }
}

pub(crate) fn keyword_chip(keyword: &str, tokens: Tokens) -> Div {
    div()
        .h(px(28.))
        .min_w(px(48.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .px(px(6.))
        .rounded(px(10.))
        .bg(tokens.accent_soft)
        .font_family(visual::MONO)
        .text_size(px(11.))
        .line_height(px(14.))
        .text_color(tokens.ink)
        .child(keyword.to_owned())
}

pub(crate) fn empty(
    glyph: Icon,
    title: &'static str,
    description: &'static str,
    palette: Palette,
) -> Div {
    let tokens = Tokens::new(palette);
    div()
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.))
        .px(px(20.))
        .text_center()
        .child(tile_box(glyph, 40., tokens))
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(tokens.ink)
                .child(title),
        )
        .child(
            div()
                .max_w(px(300.))
                .text_size(px(12.5))
                .line_height(px(19.))
                .text_color(tokens.muted)
                .child(description),
        )
}

pub(crate) fn create_button(
    _launcher: &Launcher,
    snippet: bool,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> gpui_kit::component::button::Button {
    let tokens = Tokens::new(palette);
    let label = if snippet {
        "Create Snippet"
    } else {
        "Create Script"
    };
    let variant = gpui_kit::component::button::ButtonCustomVariant::new(cx)
        .color(tokens.accent)
        .foreground(tokens.on_accent)
        .hover(tokens.accent_strong)
        .hover_foreground(tokens.on_accent)
        .active(tokens.accent_strong)
        .shadow(false);
    gpui_kit::component::button::Button::new("create-collection-entry")
        .custom(variant)
        .h(px(32.))
        .px(px(12.))
        .rounded(px(12.))
        .bg(tokens.accent)
        .text_color(tokens.on_accent)
        .cursor_pointer()
        .focus_ring(false)
        .tab_stop(false)
        .child(label)
        .on_click(cx.listener(move |this, _, window, cx| {
            if snippet {
                this.open_snippet_form(None, false, window, cx);
            } else {
                this.open_script_form(None, false, window, cx);
            }
        }))
}

pub(crate) fn library_state(launcher: &Launcher, snippet: bool, palette: Palette) -> Option<Div> {
    if launcher.smoke_fixture {
        return None;
    }
    if launcher.storage_error.is_some() {
        return Some(empty(
            Icon::Warning,
            "Local storage unavailable",
            "Check Settings for details about local storage.",
            palette,
        ));
    }
    if launcher.driver.is_none() {
        return Some(empty(
            Icon::Refresh,
            "Opening library…",
            "Loading your local collection.",
            palette,
        ));
    }
    (!launcher.collection_ready(snippet)).then(|| {
        empty(
            Icon::Warning,
            "Library unavailable",
            "Ansa couldn't open this collection.",
            palette,
        )
    })
}

pub(crate) fn dismiss_actions_layer(cx: &mut Context<Launcher>) -> Stateful<Div> {
    div()
        .id("dismiss-collection-actions")
        .absolute()
        .inset_0()
        .on_click(cx.listener(|this, _, window, cx| {
            this.toggle_feature_menu(window, cx);
            cx.notify();
        }))
}

pub(crate) fn actions(
    launcher: &Launcher,
    items: impl IntoIterator<Item = (&'static str, Icon, bool)>,
    selected: usize,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let tokens = Tokens::new(palette);
    let rows: Vec<_> = items.into_iter().collect();
    gpui::deferred(
        div()
            .id("collection-action-popover")
            .key_context("Launcher")
            .absolute()
            .right(px(16.))
            .bottom(px(8.))
            .w(px(264.))
            .rounded(px(14.))
            .border_1()
            .border_color(tokens.line_strong)
            .bg(tokens.surface)
            .shadow_lg()
            .occlude()
            .p(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(8.))
                    .h(px(32.))
                    .border_b_1()
                    .border_color(tokens.line)
                    .child(icon(Icon::Search, 14., tokens.faint))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(launcher.action_input.clone()),
                    ),
            )
            .when(rows.is_empty(), |el| {
                el.child(
                    div()
                        .px(px(8.))
                        .py(px(12.))
                        .text_size(px(13.))
                        .text_color(tokens.muted)
                        .child("No matching actions"),
                )
            })
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, (label, glyph, danger))| {
                        let color = if danger { tokens.danger } else { tokens.ink };
                        ListItem::new(("collection-action", index))
                            .selected(index == selected)
                            .h(px(32.))
                            .px(px(8.))
                            .py(px(0.))
                            .rounded(px(10.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .text_color(color)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(icon(
                                        glyph,
                                        15.,
                                        if danger { color } else { tokens.muted },
                                    ))
                                    .child(div().flex_1().truncate().child(label))
                                    .when(index == selected, |el| {
                                        el.child(icon(Icon::Right, 12., tokens.accent))
                                    }),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.local.snippet_menu.is_some() {
                                    this.local.snippet_menu = Some(index);
                                } else if this.local.script_menu.is_some() {
                                    this.local.script_menu = Some(index);
                                }
                                this.execute_feature_menu(window, cx);
                                cx.notify();
                            }))
                    }),
            ),
    )
    .with_priority(11)
    .into_any_element()
}
