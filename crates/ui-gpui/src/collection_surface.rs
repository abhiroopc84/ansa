//! Shared launcher chrome for the Snippets and Scripts collections.

use crate::launcher_view::{control, empty_state};
use crate::visual::{Icon, Palette, icon, keys, tile};
use crate::*;
use gpui::{
    AnyElement, App, ClickEvent, Div, IntoElement, MouseButton, MouseDownEvent, RenderOnce,
    ScrollHandle, Stateful, Window, px,
};
use gpui_kit::component::button::Button;
use gpui_kit::component::list::ListItem;

pub(crate) fn split(list: impl IntoElement, detail: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .child(list)
        .child(div().flex_1().min_w_0().min_h_0().flex().child(detail))
}

pub(crate) fn section(label: &'static str, palette: Palette) -> Div {
    div()
        .text_xs()
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(palette.subtle)
        .child(label)
}

pub(crate) fn list(
    label: &'static str,
    count: usize,
    scroll: &ScrollHandle,
    palette: Palette,
    rows: impl IntoIterator<Item = CollectionRow>,
) -> Stateful<Div> {
    div()
        .id(label)
        .w(gpui::relative(0.42))
        .flex_none()
        .min_h_0()
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(palette.line)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px_4()
                .pt_3()
                .pb_2()
                .child(section(label, palette))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.subtle)
                        .child(count.to_string()),
                ),
        )
        .child(
            div()
                .id("collection-rows")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(scroll)
                .px_2()
                .pb_2()
                .children(rows),
        )
}

/// Fluent builder for a collection row. Callers may append trailing badges and
/// attach click handlers; the row itself renders as a GPUI Kit `ListItem` with
/// all children in a single flex row.
type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type MouseDownHandler = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>;

#[derive(IntoElement)]
pub(crate) struct CollectionRow {
    index: usize,
    selected: bool,
    glyph: Icon,
    name: String,
    subtitle: String,
    palette: Palette,
    children: Vec<AnyElement>,
    on_click: Option<ClickHandler>,
    on_mouse_down: Vec<(MouseButton, MouseDownHandler)>,
}

impl CollectionRow {
    pub(crate) fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_any_element());
        self
    }

    pub(crate) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    #[allow(dead_code)]
    pub(crate) fn on_mouse_down(
        mut self,
        button: MouseButton,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_mouse_down.push((button, Box::new(handler)));
        self
    }
}

impl RenderOnce for CollectionRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Self {
            index,
            selected,
            glyph,
            name,
            subtitle,
            palette,
            children,
            on_click,
            on_mouse_down,
        } = self;
        let mut item = ListItem::new(("collection-item", index))
            .selected(selected)
            .h(px(44.))
            .flex_none()
            .gap_2()
            .px_2()
            .py(px(0.))
            .rounded(px(7.))
            .cursor_pointer()
            .active(|el| el.bg(palette.field))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(tile(glyph, 28., palette).relative())
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().text_sm().truncate().child(name))
                            .when(!subtitle.is_empty(), |el| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(palette.subtle)
                                        .truncate()
                                        .child(subtitle),
                                )
                            }),
                    )
                    .children(children),
            );
        if let Some(handler) = on_click {
            item = item.on_click(move |event, window, cx| handler(event, window, cx));
        }
        for (button, handler) in on_mouse_down {
            item = item.on_mouse_down(button, move |event, window, cx| handler(event, window, cx));
        }
        item
    }
}

pub(crate) fn row(
    index: usize,
    selected: bool,
    glyph: Icon,
    text: (&str, &str),
    palette: Palette,
    _launcher: &Launcher,
    _cx: &mut Context<Launcher>,
) -> CollectionRow {
    let (name, subtitle) = text;
    CollectionRow {
        index,
        selected,
        glyph,
        name: name.to_owned(),
        subtitle: subtitle.to_owned(),
        palette,
        children: Vec::new(),
        on_click: None,
        on_mouse_down: Vec::new(),
    }
}

pub(crate) fn heading(glyph: Icon, name: &str, palette: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(tile(glyph, 36., palette))
        .child(
            div()
                .min_w_0()
                .text_lg()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .truncate()
                .child(name.to_owned()),
        )
}

pub(crate) fn empty(
    glyph: Icon,
    title: &'static str,
    description: &'static str,
    palette: Palette,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .pb_6()
        .px_5()
        .text_center()
        .child(
            empty_state(glyph, title, description, palette)
                .flex_none()
                .h_auto(),
        )
}

pub(crate) fn button(
    id: &'static str,
    label: &str,
    shortcut: &[&str],
    palette: Palette,
    _launcher: &Launcher,
    cx: &mut Context<Launcher>,
) -> Button {
    control(id, palette, cx)
        .text_color(palette.theme.text)
        .cursor_pointer()
        .active(|style| style.bg(palette.key))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_start()
                .gap_2()
                .text_size(px(12.))
                .font_weight(gpui::FontWeight::MEDIUM)
                .child(div().relative().child(label.to_owned()))
                .when(!shortcut.is_empty(), |el| {
                    el.child(keys(shortcut, palette).relative())
                }),
        )
}

pub(crate) fn create_button(
    launcher: &Launcher,
    snippet: bool,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> Button {
    button(
        "create-collection-entry",
        if snippet {
            "Create Snippet"
        } else {
            "Create Script"
        },
        &[],
        palette,
        launcher,
        cx,
    )
    .h(px(32.))
    .px_3()
    .border_1()
    .border_color(palette.line)
    .bg(palette.field)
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
            "Ansa couldn’t open this collection.",
            palette,
        )
    })
}

pub(crate) fn footer(
    launcher: &Launcher,
    glyph: Icon,
    title: &'static str,
    primary: Option<&'static str>,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> Div {
    let editing = launcher.form_open();
    let menu_open = launcher.feature_menu_open();
    let screen = launcher
        .local
        .form
        .as_ref()
        .map_or(title, |form| form.title());
    let save = launcher.local.form.as_ref().map(|form| {
        if form.is_snippet() {
            "Save Snippet"
        } else {
            "Save Script"
        }
    });
    div()
        .h(px(42.))
        .flex_none()
        .px_3()
        .bg(palette.footer)
        .border_t_1()
        .border_color(palette.line)
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .flex()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(icon(glyph, 15., palette.subtle))
                .child(div().text_xs().truncate().child(screen)),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap_1()
                .when(editing, |el| {
                    el.child(
                        button(
                            "collection-cancel",
                            "Cancel",
                            &["Esc"],
                            palette,
                            launcher,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.cancel_collection_editor(window, cx);
                            cx.notify();
                        })),
                    )
                })
                .when_some(save.or(primary), |el, label| {
                    el.child(
                        button(
                            "collection-primary",
                            label,
                            if editing { &["Ctrl", "↵"] } else { &["↵"] },
                            palette,
                            launcher,
                            cx,
                        )
                        .when(editing, |el| el.bg(palette.theme.surface_raised))
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                if label == "New Snippet" {
                                    this.open_snippet_form(None, false, window, cx);
                                } else if label == "New Script" {
                                    this.open_script_form(None, false, window, cx);
                                } else if !this.feature_menu_open() {
                                    this.execute_primary(window, cx);
                                }
                            },
                        )),
                    )
                })
                .when(!editing, |el| {
                    el.when(primary.is_some(), |el| {
                        el.child(div().h(px(16.)).w(px(1.)).bg(palette.line))
                    })
                    .child(
                        button(
                            "collection-actions",
                            "Actions",
                            &["Ctrl", "K"],
                            palette,
                            launcher,
                            cx,
                        )
                        .when(menu_open, |el| el.bg(palette.theme.surface_raised))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_feature_menu(window, cx);
                            cx.notify();
                        })),
                    )
                }),
        )
}

pub(crate) fn actions(
    launcher: &Launcher,
    items: impl IntoIterator<Item = (&'static str, Icon, bool)>,
    selected: usize,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let rows: Vec<_> = items.into_iter().collect();
    gpui::deferred(
        div()
            .id("collection-action-popover")
            .absolute()
            .right(px(12.))
            .bottom(px(8.))
            .w(px(254.))
            .rounded(px(10.))
            .border_1()
            .border_color(palette.line)
            .bg(palette.theme.surface)
            .shadow_lg()
            .occlude()
            .p_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .h(px(32.))
                    .border_b_1()
                    .border_color(palette.line)
                    .child(icon(Icon::Search, 14., palette.subtle))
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
                        .px_2()
                        .py_3()
                        .text_sm()
                        .text_color(palette.subtle)
                        .child("No matching actions"),
                )
            })
            .children(
                rows.into_iter()
                    .enumerate()
                    .map(|(index, (label, glyph, danger))| {
                        let color = if danger {
                            palette.theme.danger
                        } else {
                            palette.theme.text
                        };
                        ListItem::new(("collection-action", index))
                            .selected(index == selected)
                            .h(px(31.))
                            .px_2()
                            .py(px(0.))
                            .gap_2()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .text_sm()
                            .text_color(color)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(icon(
                                        glyph,
                                        15.,
                                        if danger { color } else { palette.subtle },
                                    ))
                                    .child(div().flex_1().child(label))
                                    .when(index == selected, |el| el.child(keys(&["↵"], palette))),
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
