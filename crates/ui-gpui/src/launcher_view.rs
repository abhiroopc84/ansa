use super::*;
use gpui::{App, Div, FontWeight, Hsla, SharedString, div, px};
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::{FocusableExt as _, Sizable as _};
use visual::{Icon, Palette, command_tile, icon, keys, tile};

/// The shared ghost/action button look used by the launcher chrome.
pub(super) fn control(id: impl Into<gpui::ElementId>, palette: Palette, cx: &App) -> Button {
    let theme = palette.theme;
    let variant = ButtonCustomVariant::new(cx)
        .color(theme.background.opacity(0.0))
        .foreground(theme.muted_text)
        .hover_foreground(theme.text)
        .hover(palette.hover)
        .active(theme.surface_raised)
        .shadow(false);
    Button::new(id)
        .custom(variant)
        .small()
        .rounded(px(6.))
        .h(px(28.))
        .px_2()
        .flex_none()
        .cursor_pointer()
        .focus_ring(false)
        .tab_stop(false)
}

/// Attach a GPUI Kit tooltip through GPUI's native tooltip host.
///
/// Native tooltips work whether or not the component Root is mounted (Linux
/// keeps its own frameless client-decorated root), and render the same themed
/// bubble as managed component tooltips.
pub(crate) fn with_tooltip(mut button: Button, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    <Button as gpui::InteractiveElement>::interactivity(&mut button).tooltip(move |window, cx| {
        gpui_kit::component::tooltip::Tooltip::new(label.clone()).build(window, cx)
    });
    button
}

pub(super) fn icon_control(
    id: &'static str,
    glyph: Icon,
    color: Hsla,
    palette: Palette,
    cx: &App,
) -> Button {
    control(id, palette, cx)
        .size(px(28.))
        .px(px(0.))
        .child(icon(glyph, 16., color))
}

pub(super) fn empty_state(
    glyph: Icon,
    title: &str,
    description: impl Into<SharedString>,
    palette: Palette,
) -> Empty {
    Empty::new()
        .size_full()
        .flex_1()
        .border_0()
        .p_0()
        .gap_0()
        .justify_center()
        .items_center()
        .text_center()
        .header(
            EmptyHeader::new()
                .gap_2()
                .items_center()
                .media(EmptyMedia::new().mb_0().child(tile(glyph, 40., palette)))
                .title(
                    EmptyTitle::new()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.to_owned()),
                )
                .description(
                    EmptyDescription::new()
                        .mt_1()
                        .max_w(px(300.))
                        .text_size(px(12.5))
                        .line_height(px(19.))
                        .text_color(palette.theme.muted_text)
                        .child(description.into()),
                ),
        )
}

impl Launcher {
    pub(crate) fn result_artwork(
        &self,
        command: &Command,
        size: f32,
        palette: Palette,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        #[cfg(windows)]
        if command.search_role == ansa_domain::SearchRole::WindowManagement
            && let Some(region) = self
                .local
                .window_config
                .settings
                .operation(command.id.local())
                .and_then(|operation| operation.preview())
        {
            return crate::visual::window_layout_tile(region, size, palette);
        }
        #[cfg(windows)]
        if command.search_role == ansa_domain::SearchRole::WindowManagement
            && let Some(region) = self
                .local
                .window_config
                .settings
                .presets
                .get(command.id.local())
                .and_then(|preset| {
                    ansa_platform_api::window::management::Region::from_edges(preset.edges)
                })
        {
            return crate::visual::window_layout_tile(region, size, palette);
        }
        if command.search_role == ansa_domain::SearchRole::WindowManagement
            && let Some(region) = ansa_platform_api::window::management::command(command.id.local())
                .and_then(|definition| definition.operation.preview())
        {
            return crate::visual::window_layout_tile(region, size, palette);
        }
        if let Some(image) = self.search_result_thumbnail(command) {
            return div()
                .size(px(size))
                .flex_none()
                .rounded(px(6.))
                .overflow_hidden()
                .bg(palette.theme.surface)
                .child(
                    gpui::img(image)
                        .size_full()
                        .object_fit(gpui::ObjectFit::Contain),
                );
        }
        command_tile(
            result_presentation::command(command).glyph,
            self.icon_sources.get(&command.id).map(String::as_str),
            &self.data_dir.join("icons"),
            size,
            palette,
            window,
            cx,
        )
    }

    pub(super) fn actions_panel(
        &self,
        panel: &ActionPanel,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = palette.theme;
        let token = panel.target().token();
        let target_changed = !panel.is_current(&self.engine);
        let (target_title, artwork) = match panel.target() {
            PanelTarget::Calculator { expression, .. } => {
                (expression.as_str(), tile(Icon::Calculator, 20., palette))
            }
            PanelTarget::Command { id, .. } => self
                .engine
                .results()
                .iter()
                .find(|command| &command.id == id)
                .map_or_else(
                    || ("Command unavailable", tile(Icon::Warning, 20., palette)),
                    |command| {
                        (
                            command.title.as_str(),
                            self.result_artwork(command, 20., palette, window, cx),
                        )
                    },
                ),
        };
        let menu = div()
            .id(SharedString::from(format!(
                "actions-menu:{}:{}",
                token.invocation(),
                token.revision()
            )))
            .absolute()
            .right_2()
            .bottom_2()
            .w((window.viewport_size().width - px(18.)).min(px(340.)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(12.))
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .shadow_2xl()
            .occlude();
        #[cfg(feature = "upstream-candidate")]
        let menu = menu
            .role(Role::Menu)
            .aria_label("Actions")
            .aria_size_of_set(panel.visible_entries().len());

        menu.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py(px(10.))
                .border_b_1()
                .border_color(palette.line)
                .text_size(px(12.5))
                .font_weight(FontWeight::MEDIUM)
                .child(artwork)
                .child(div().min_w_0().truncate().child(target_title.to_owned())),
        )
        .when(target_changed, |el| {
            el.child(
                div()
                    .px_3()
                    .py_1()
                    .text_size(px(12.))
                    .text_color(theme.danger)
                    .child("Target changed · Esc to close"),
            )
        })
        .child(
            div()
                .p(px(6.))
                .children(
                    panel
                        .visible_entries()
                        .iter()
                        .enumerate()
                        .map(|(index, entry)| {
                            let action = entry.id;
                            let target = panel.target().clone();
                            let selected = panel.selected_index() == Some(index);
                            let glyph = match action {
                                ActionId::Primary => Icon::Open,
                                ActionId::CopyTarget => Icon::Copy,
                                ActionId::ToggleFavorite => Icon::Pin,
                                ActionId::MoveFavoriteUp | ActionId::MoveFavoriteDown => {
                                    Icon::WindowMove
                                }
                                ActionId::AssignAlias | ActionId::AssignHotkey => Icon::Doc,
                                ActionId::EditScript => Icon::Code,
                                ActionId::ResetRanking => Icon::Refresh,
                                ActionId::CancelRun => Icon::WindowClose,
                                ActionId::ConfigureWindowCommand
                                | ActionId::WindowManagementSettings => Icon::Settings,
                                ActionId::DuplicateWindowCommand => Icon::Copy,
                            };
                            ListItem::new(SharedString::from(format!(
                                "action:{}:{}:{}",
                                action_slug(action),
                                token.invocation(),
                                token.revision()
                            )))
                            .selected(selected)
                            .cursor_pointer()
                            .accessibility_label(entry.title.clone())
                            .h(px(32.))
                            .px(px(8.))
                            .py(px(0.))
                            .rounded(px(6.))
                            .text_size(px(13.))
                            .line_height(px(19.5))
                            .on_mouse_enter(cx.listener(move |this, _, _, cx| {
                                if this.is_composing(cx) {
                                    return;
                                }
                                if let Some(panel) = this.panel.as_mut()
                                    && panel.target().token() == token
                                    && panel.selected_id() != Some(action)
                                    && panel
                                        .visible_entries()
                                        .get(index)
                                        .is_some_and(|entry| entry.id == action)
                                {
                                    panel.select_index(index);
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this
                                    .panel
                                    .as_ref()
                                    .is_some_and(|panel| panel.target() == &target)
                                {
                                    this.execute_panel(Some(action), window, cx);
                                }
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(icon(glyph, 16., theme.muted_text))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(entry.title.clone()),
                                    )
                                    .when_some(entry.shortcut.as_deref(), |el, shortcut| {
                                        let labels: Vec<_> = if shortcut == "Enter" {
                                            vec!["↵"]
                                        } else {
                                            shortcut.split('+').collect()
                                        };
                                        el.child(keys(&labels, palette))
                                    }),
                            )
                        }),
                )
                .when(panel.visible_entries().is_empty(), |el| {
                    el.child(
                        div()
                            .px_2()
                            .py_2()
                            .text_size(px(13.))
                            .text_color(theme.muted_text)
                            .child("No matching actions"),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(palette.line)
                .child(icon(Icon::Search, 14., palette.subtle))
                .child(div().flex_1().min_w_0().child(self.action_input.clone())),
        )
    }
}
