use ansa_platform_api::window::management::Operation;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
use ansa_platform_api::window::management::Region;
#[cfg(windows)]
use ansa_platform_api::window::management::{self, Target};
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
use gpui::AnyElement;
use gpui::{AnimationExt as _, Div, FontWeight, SpringAnimation, SpringConfig};

use crate::feature_mode::FeatureMode;
use crate::result_presentation::window_glyph;
use crate::views::windows::WindowMode;
use crate::visual::{self, Palette};
use crate::*;
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::{FocusableExt as _, Sizable as _};

#[derive(Clone, Copy, Debug)]
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub(crate) enum MenuAction {
    Apply(Operation),
    Layouts,
    Displays,
    #[cfg(target_os = "linux")]
    Workspaces,
    #[cfg(target_os = "linux")]
    SwitchWorkspaces,
    #[cfg(target_os = "linux")]
    SwitchWorkspace(ansa_platform_api::window::management::X11WorkspaceSelection),
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    Grid,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    WindowSettings,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    SaveGrid,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    SetPreference(WindowPreference),
    #[cfg(windows)]
    Configure,
    #[cfg(windows)]
    Favorite,
    #[cfg(windows)]
    Settings,
    #[cfg(windows)]
    Duplicate,
    #[cfg(windows)]
    RunCommand,
    #[cfg(windows)]
    Geometry(bool),
}

#[derive(Debug)]
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub(crate) struct WindowMenu {
    #[cfg(windows)]
    pub(crate) target: Option<Target>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) target: Option<crate::feature_mode::UnixWindowTarget>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    pub(crate) grid: Option<GridSelection>,
    #[cfg(windows)]
    pub(crate) command: Option<String>,
    pub(crate) title: String,
    pub(crate) selected: usize,
    pub(crate) scroll: gpui::ScrollHandle,
    pub(crate) items: Vec<(String, MenuAction)>,
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl WindowMenu {
    pub(crate) fn unix(
        target: crate::feature_mode::UnixWindowTarget,
        title: String,
        ids: &[&str],
    ) -> Self {
        let mut items = vec![("Focus Window".into(), MenuAction::Apply(Operation::Focus))];
        if !ids.is_empty() {
            items.push(("Apply Window Layout…".into(), MenuAction::Layouts));
            items.push(("Move to Display…".into(), MenuAction::Displays));
            items.push((
                "Window Management Settings…".into(),
                MenuAction::WindowSettings,
            ));
        }
        if ids.contains(&"left-half") {
            items.push(("Window Grid…".into(), MenuAction::Grid));
        }
        #[cfg(target_os = "linux")]
        if ids.contains(&"move-to-workspace") {
            items.push(("Move Window to Workspace…".into(), MenuAction::Workspaces));
        }
        #[cfg(target_os = "linux")]
        if ids.contains(&"switch-workspace") {
            use ansa_platform_api::window::management::X11WorkspaceSelection::Step;
            items.extend([
                ("Switch to Workspace…".into(), MenuAction::SwitchWorkspaces),
                (
                    "Next Workspace".into(),
                    MenuAction::SwitchWorkspace(Step(1)),
                ),
                (
                    "Previous Workspace".into(),
                    MenuAction::SwitchWorkspace(Step(-1)),
                ),
            ]);
        }
        for id in [
            "maximize",
            "minimize",
            "restore",
            "center",
            "undo",
            "topmost",
            "fullscreen",
            "next-workspace",
            "previous-workspace",
            "close",
        ] {
            if ids.contains(&id)
                && let Some(definition) = ansa_platform_api::window::management::command(id)
            {
                items.push((
                    definition.title.into(),
                    MenuAction::Apply(definition.operation),
                ));
            }
        }
        Self {
            target: Some(target),
            grid: None,
            title,
            selected: 0,
            scroll: gpui::ScrollHandle::new(),
            items,
        }
    }

    pub(crate) fn unix_settings(settings: &ansa_alpha::window_settings::WindowSettings) -> Self {
        use WindowPreference::*;
        let toggles = [
            ("Cycle Fractions", settings.cycle_fractions, CycleFractions),
            ("Cycle Displays", settings.cycle_displays, CycleDisplays),
            (
                "Scale Across Displays",
                settings.scale_on_display,
                ScaleDisplays,
            ),
        ];
        let mut items = toggles
            .into_iter()
            .map(|(name, enabled, preference)| {
                let action = if enabled { "Turn Off" } else { "Turn On" };
                (
                    format!("{action} {name}"),
                    MenuAction::SetPreference(preference),
                )
            })
            .collect::<Vec<_>>();
        items.push((
            "Disable Window Gaps".into(),
            MenuAction::SetPreference(Gaps(0)),
        ));
        for size in [4, 8, 16, 24] {
            items.push((
                format!("Set Window Gaps to {size} px"),
                MenuAction::SetPreference(Gaps(size)),
            ));
        }
        let gaps = if settings.gaps_enabled {
            let [horizontal, vertical, edge_x, edge_y] = settings.gaps;
            format!("Gaps {horizontal}/{vertical} · Edges {edge_x}/{edge_y} px")
        } else {
            "Gaps Off".into()
        };
        Self {
            target: None,
            grid: None,
            title: format!("Window Settings · {gaps}"),
            selected: 0,
            scroll: gpui::ScrollHandle::new(),
            items,
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[derive(Clone, Copy, Debug)]
pub(crate) enum WindowPreference {
    CycleFractions,
    CycleDisplays,
    ScaleDisplays,
    Gaps(u16),
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
impl WindowPreference {
    pub(crate) fn apply(self, settings: &mut ansa_alpha::window_settings::WindowSettings) {
        match self {
            Self::CycleFractions => {
                settings.cycle_fractions = !settings.cycle_fractions;
                if settings.cycle_fractions {
                    settings.cycle_displays = false;
                }
            }
            Self::CycleDisplays => {
                settings.cycle_displays = !settings.cycle_displays;
                if settings.cycle_displays {
                    settings.cycle_fractions = false;
                }
            }
            Self::ScaleDisplays => settings.scale_on_display = !settings.scale_on_display,
            Self::Gaps(pixels) => {
                settings.gaps_enabled = pixels != 0;
                if settings.gaps_enabled {
                    settings.gaps = [pixels; 4];
                }
            }
        }
    }
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GridSelection {
    pub(crate) anchor: [u8; 2],
    pub(crate) cursor: [u8; 2],
    pub(crate) extending: bool,
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
impl GridSelection {
    pub(crate) fn select(&mut self, cell: [u8; 2]) {
        self.cursor = cell;
        if !self.extending {
            self.anchor = cell;
        }
        self.extending = !self.extending;
    }

    pub(crate) fn region(self) -> Region {
        let [ax, ay] = self.anchor;
        let [x, y] = self.cursor;
        Region::from_edges([
            ax.min(x) * 20,
            ay.min(y) * 30,
            (ax.max(x) + 1) * 20,
            (ay.max(y) + 1) * 30,
        ])
        .expect("bounded window grid coordinates")
    }
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub(crate) fn grid_cells(
    active: Option<[u8; 4]>,
    palette: Palette,
    cx: &mut Context<Launcher>,
    select: fn(&mut Launcher, [u8; 2], &mut Window, &mut Context<Launcher>),
) -> Div {
    div().flex().flex_col().gap_1().children(
        (0..4u8)
            .map(|y| {
                div().flex().gap_1().children(
                    (0..6u8)
                        .map(|x| {
                            let selected = active.is_some_and(|[l, t, r, b]| {
                                x * 20 >= l && (x + 1) * 20 <= r && y * 30 >= t && (y + 1) * 30 <= b
                            });
                            let cell_bg = if selected {
                                palette.accent_text.opacity(0.55)
                            } else {
                                palette.theme.surface
                            };
                            let variant = ButtonCustomVariant::new(cx)
                                .color(palette.accent_text)
                                .foreground(palette.theme.text)
                                .hover_foreground(palette.theme.text)
                                .hover(cell_bg)
                                .active(cell_bg)
                                .shadow(false);
                            Button::new(("grid-cell", usize::from(y * 6 + x)))
                                .custom(variant)
                                .small()
                                .w(px(20.))
                                .h(px(20.))
                                .p(px(0.))
                                .rounded(px(5.))
                                .border_1()
                                .border_color(palette.line)
                                .bg(cell_bg)
                                .cursor_pointer()
                                .focus_ring(false)
                                .tab_stop(false)
                                .accessibility_label(format!(
                                    "Window grid row {}, column {}",
                                    y + 1,
                                    x + 1
                                ))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    select(this, [x, y], window, cx)
                                }))
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<Vec<_>>(),
    )
}

#[cfg(windows)]
impl WindowMenu {
    pub(crate) fn new(target: Option<Target>, title: String) -> Self {
        let items = [
            ("Focus Window", MenuAction::Apply(Operation::Focus)),
            ("Apply Window Layout…", MenuAction::Layouts),
            ("Maximize Window", MenuAction::Apply(Operation::Maximize)),
            ("Minimize Window", MenuAction::Apply(Operation::Minimize)),
            ("Restore Window", MenuAction::Apply(Operation::Restore)),
            ("Resize Window…", MenuAction::Geometry(true)),
            ("Move Window…", MenuAction::Geometry(false)),
            (
                "Restore Previous Size and Position",
                MenuAction::Apply(Operation::Undo),
            ),
            (
                "Center Window",
                MenuAction::Apply(Operation::Move(
                    management::Anchor::Center,
                    management::Anchor::Center,
                )),
            ),
            ("Move to Display…", MenuAction::Displays),
            (
                "Toggle Always on Top",
                MenuAction::Apply(Operation::ToggleTopmost),
            ),
            ("Close Window", MenuAction::Apply(Operation::Close)),
        ]
        .into_iter()
        .map(|(label, action)| (label.into(), action))
        .collect();
        Self {
            target,
            command: None,
            title,
            selected: 0,
            scroll: gpui::ScrollHandle::new(),
            items,
        }
    }

    pub(crate) fn command(
        id: String,
        title: String,
        primary: &'static str,
        duplicate: bool,
        favorite: bool,
    ) -> Self {
        let mut items = vec![
            (primary.into(), MenuAction::RunCommand),
            ("Configure Alias and Hotkey".into(), MenuAction::Configure),
            (
                if favorite {
                    "Remove from Favorites"
                } else {
                    "Add to Favorites"
                }
                .into(),
                MenuAction::Favorite,
            ),
        ];
        if duplicate {
            items.push(("Duplicate as Custom Command".into(), MenuAction::Duplicate));
        }
        items.push(("Window Management Settings".into(), MenuAction::Settings));
        Self {
            target: None,
            command: Some(id),
            title,
            selected: 0,
            scroll: gpui::ScrollHandle::new(),
            items,
        }
    }
}

fn operation_tile(operation: Operation, size: f32, palette: Palette) -> Div {
    operation.preview().map_or_else(
        || visual::tile(window_glyph(operation), size, palette),
        |region| visual::window_layout_tile(region, size, palette),
    )
}

pub(crate) fn body(
    launcher: &Launcher,
    mode: &WindowMode,
    palette: Palette,
    window: &mut Window,
    cx: &mut Context<Launcher>,
) -> Div {
    use crate::design::{
        Tokens, action_area, action_button, group_label, preview_column, split_layout,
    };
    use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};

    let tokens = Tokens::new(palette);
    let icons = launcher.data_dir.join("icons");
    let mut family = "";
    let rows: Vec<AnyElement> = mode
        .rows()
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let selected = mode.selected().is_some_and(|item| item.id == row.id);
            let group = if row.frequent && mode.query().is_empty() {
                "Frequently Used"
            } else {
                &row.display
            };
            let show_family = mode.catalog && family != group;
            family = group;
            let artwork = row.operation.map_or_else(
                || {
                    visual::command_tile(
                        if mode.catalog {
                            Icon::WindowLayout
                        } else {
                            Icon::Windows
                        },
                        row.icon_source.as_deref(),
                        &icons,
                        28.,
                        palette,
                        window,
                        cx,
                    )
                },
                |operation| operation_tile(operation, 28., palette),
            );
            let subtitle = if row.focused {
                format!("{} · Previous window", row.app)
            } else if !row.state.is_empty() && row.state != "normal" {
                format!("{} · {}", row.app, row.state)
            } else {
                row.app.clone()
            };
            let trailing = if mode.catalog {
                row.shortcut.clone()
            } else {
                row.display.clone()
            };
            let row_id = row.id;
            div()
                .when(show_family, |el| {
                    el.child(group_label(group.to_owned(), tokens))
                })
                .child(
                    div().relative().w_full().px(px(8.)).child(
                        ListItem::new(("window-row", index))
                            .selected(selected)
                            .accessibility_label(row.title.clone())
                            .h(px(50.))
                            .w_full()
                            .px(px(12.))
                            .py(px(0.))
                            .rounded(px(16.))
                            .cursor_pointer()
                            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                let changed = matches!(
                                    this.local.mode.as_ref(),
                                    Some(FeatureMode::Windows(mode))
                                        if mode
                                            .selected()
                                            .is_none_or(|selected| selected.id != row_id)
                                );
                                if changed {
                                    this.select_feature_row(index, cx);
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(
                                move |this, event: &gpui::ClickEvent, window, cx| {
                                    this.select_feature_row(index, cx);
                                    this.focus_feature_search(window, cx);
                                    if event.click_count() == 2 {
                                        this.feature_activate(window, cx);
                                    }
                                    cx.notify();
                                },
                            ))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .child(artwork)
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
                                                    .child(row.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(12.))
                                                    .line_height(px(16.))
                                                    .text_color(tokens.faint)
                                                    .child(subtitle),
                                            ),
                                    )
                                    .when(!trailing.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .flex_none()
                                                .text_size(px(11.5))
                                                .text_color(tokens.faint)
                                                .child(trailing.clone()),
                                        )
                                    }),
                            ),
                    ),
                )
                .into_any_element()
        })
        .collect();

    let tab =
        |label: &'static str, active: bool, target: &'static str, cx: &mut Context<Launcher>| {
            let bg = if active {
                tokens.raised
            } else {
                tokens.bg.opacity(0.0)
            };
            let fg = if active { tokens.ink } else { tokens.faint };
            let variant = ButtonCustomVariant::new(cx)
                .color(bg)
                .foreground(fg)
                .hover(tokens.raised)
                .hover_foreground(tokens.ink)
                .active(tokens.raised)
                .shadow(false);
            Button::new(SharedString::from(format!("window-mode-tab:{label}")))
                .custom(variant)
                .h(px(28.))
                .px(px(10.))
                .rounded(px(10.))
                .bg(bg)
                .text_color(fg)
                .text_size(px(12.5))
                .cursor_pointer()
                .focus_ring(false)
                .tab_stop(false)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.is_composing(cx) {
                        return;
                    }
                    this.set_window_query(target, window, cx);
                    this.focus_feature_search(window, cx);
                    cx.notify();
                }))
                .child(label)
        };

    let list_pane = div()
        .flex_1()
        .min_h_0()
        .w_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(12.))
                .py(px(8.))
                .border_b_1()
                .border_color(tokens.line)
                .child(tab("Windows", !mode.catalog, "windows ", cx))
                .child(tab("Layouts", mode.catalog, "window management ", cx)),
        )
        .child(
            div()
                .id("window-surface-list")
                .track_scroll(&launcher.collection_scroll)
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .py(px(4.))
                .when(mode.rows().is_empty(), |el| {
                    let message = if mode.query().is_empty() {
                        mode.status()
                    } else {
                        "No matching windows or layouts"
                    };
                    el.child(
                        div()
                            .p(px(16.))
                            .text_size(px(13.))
                            .text_color(tokens.muted)
                            .child(message.to_owned()),
                    )
                })
                .children(rows),
        );

    let selected = mode.selected();
    let preview = window_preview(selected, palette, &icons, window, cx);
    let buttons = {
        let mut buttons = Vec::new();
        if let Some(row) = selected {
            let label = row
                .operation
                .map(|operation| operation.primary().to_owned())
                .or_else(|| launcher.window_action_label().map(str::to_owned))
                .unwrap_or_else(|| "Open".to_owned());
            let glyph = row
                .operation
                .map(window_glyph)
                .unwrap_or(Icon::WindowLayout);
            buttons.push(action_button(
                "window-grid-primary",
                0,
                label,
                glyph,
                true,
                false,
                tokens,
                cx,
                cx.listener(|this, _, window, cx| {
                    this.execute_primary(window, cx);
                }),
            ));
            buttons.push(action_button(
                "window-grid-actions",
                1,
                "All actions",
                Icon::Layers,
                false,
                false,
                tokens,
                cx,
                cx.listener(|this, _, window, cx| {
                    this.toggle_feature_menu(window, cx);
                    cx.notify();
                }),
            ));
        }
        action_area(tokens, buttons, cx)
    };
    let right = preview_column(preview, Some(buttons));
    split_layout(list_pane, right, tokens.line)
        .relative()
        .h_full()
        .min_h_0()
}

fn info_line(
    label: &'static str,
    value: impl Into<SharedString>,
    tokens: crate::design::Tokens,
) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .py(px(3.))
        .child(
            div()
                .flex_none()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(tokens.faint)
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(tokens.muted)
                .child(value.into()),
        )
}

fn window_preview(
    row: Option<&crate::views::windows::WindowRow>,
    palette: Palette,
    icons: &std::path::Path,
    window: &mut Window,
    cx: &mut Context<Launcher>,
) -> Div {
    use crate::design::{Tokens, empty_message, tile_box};

    let tokens = Tokens::new(palette);
    let Some(row) = row else {
        return empty_message(
            "Select a window or layout",
            "Use the list to preview a window or arrangement.",
            tokens,
        );
    };
    let region = row.operation.and_then(|operation| operation.preview());
    let mut body = div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(16.))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(18.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens.ink)
                        .child(row.title.clone()),
                )
                .when(!row.shortcut.is_empty(), |el| {
                    el.child(crate::design::keycaps(
                        &row.shortcut.split_whitespace().collect::<Vec<_>>(),
                        tokens,
                    ))
                }),
        )
        .child(
            div()
                .mt(px(4.))
                .text_size(px(12.5))
                .line_height(px(18.))
                .text_color(tokens.muted)
                .child(format!("{} · {}", row.app, row.display)),
        );
    if let Some(region) = region {
        let [x, y, width, height] = region.normalized();
        let spring = SpringConfig::new(600.0, 48.0, 1.0);
        let preview_rect = div()
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(14.))
            .border_1()
            .border_color(tokens.accent)
            .bg(tokens.accent_soft)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .border_b_1()
                    .border_color(tokens.accent.opacity(0.35))
                    .px(px(8.))
                    .py(px(6.))
                    .child(div().size(px(6.)).rounded_full().bg(tokens.accent))
                    .child(
                        div()
                            .truncate()
                            .font_family(visual::MONO)
                            .text_size(px(10.5))
                            .text_color(tokens.ink)
                            .child(row.title.clone()),
                    ),
            );
        // Each spring owns one geometry fraction; full-size intermediate layers
        // keep percentage sizing measured against the same display box.
        let height_layer = div()
            .absolute()
            .left_0()
            .top_0()
            .w_full()
            .h_full()
            .p(px(4.))
            .with_spring(
                "window-preview-height",
                SpringAnimation::new(spring).to(height).with_epsilon(0.0002),
                |this, value| this.h(gpui::relative(value)),
            )
            .child(preview_rect);
        let width_layer = div()
            .absolute()
            .left_0()
            .top_0()
            .w_full()
            .h_full()
            .with_spring(
                "window-preview-width",
                SpringAnimation::new(spring).to(width).with_epsilon(0.0002),
                |this, value| this.w(gpui::relative(value)),
            )
            .child(height_layer);
        let top_layer = div()
            .absolute()
            .left_0()
            .top_0()
            .w_full()
            .h_full()
            .with_spring(
                "window-preview-top",
                SpringAnimation::new(spring).to(y).with_epsilon(0.0002),
                |this, value| this.top(gpui::relative(value)),
            )
            .child(width_layer);
        let left_layer = div()
            .absolute()
            .left_0()
            .top_0()
            .w_full()
            .h_full()
            .with_spring(
                "window-preview-left",
                SpringAnimation::new(spring).to(x).with_epsilon(0.0002),
                |this, value| this.left(gpui::relative(value)),
            )
            .child(top_layer);
        body = body.child(
            div()
                .relative()
                .mt(px(20.))
                .flex_1()
                .min_h(px(120.))
                .w_full()
                .rounded(px(16.))
                .border_1()
                .border_dashed()
                .border_color(tokens.line_strong.opacity(0.7))
                .bg(tokens.bg)
                .p(px(12.))
                .child(
                    div()
                        .relative()
                        .size_full()
                        .overflow_hidden()
                        .child(left_layer),
                ),
        );
    } else {
        body = body
            .child(
                div()
                    .mt(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .child(if row.icon_source.is_some() {
                        visual::command_tile(
                            if row.command_id.is_some() {
                                Icon::WindowLayout
                            } else {
                                Icon::Windows
                            },
                            row.icon_source.as_deref(),
                            icons,
                            48.,
                            palette,
                            window,
                            cx,
                        )
                    } else {
                        tile_box(
                            if row.command_id.is_some() {
                                Icon::WindowLayout
                            } else {
                                Icon::Windows
                            },
                            48.,
                            tokens,
                        )
                    })
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(14.))
                                    .line_height(px(20.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(tokens.ink)
                                    .child(row.app.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.))
                                    .line_height(px(17.))
                                    .text_color(tokens.faint)
                                    .when(row.state.is_empty(), |el| el.child("Window command"))
                                    .when(!row.state.is_empty(), |el| {
                                        el.child(row.state.to_owned())
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(20.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(tokens.line)
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(info_line(
                        "Type",
                        if row.command_id.is_some() {
                            "Window layout"
                        } else {
                            "Application window"
                        },
                        tokens,
                    ))
                    .when(!row.state.is_empty(), |el| {
                        el.child(info_line("State", row.state, tokens))
                    })
                    .child(info_line("Display", row.display.clone(), tokens))
                    .when(!row.shortcut.is_empty(), |el| {
                        el.child(info_line("Shortcut", row.shortcut.clone(), tokens))
                    }),
            );
    }
    div().size_full().flex().flex_col().child(
        div()
            .id("window-preview")
            .flex_1()
            .min_h_0()
            .size_full()
            .overflow_y_scroll()
            .p(px(24.))
            .child(body),
    )
}

fn heading(title: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .px_3()
        .py_1()
        .text_xs()
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.subtle)
        .child(title.into())
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
pub(crate) fn panel(
    launcher: &Launcher,
    menu: &WindowMenu,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let rows = launcher.window_menu_items();
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    let grid = menu.grid.map(|grid| {
        div()
            .px_2()
            .py_2()
            .child(grid_cells(
                Some(grid.region().edges()),
                palette,
                cx,
                Launcher::select_unix_grid_cell,
            ))
            .child(
                div()
                    .pt_1()
                    .text_xs()
                    .text_color(palette.subtle)
                    .child("Click two corners, then Apply Grid."),
            )
    });
    #[cfg(windows)]
    let grid = None::<Div>;
    gpui::deferred(
        div()
            .id("window-action-popover")
            .key_context("Launcher")
            .absolute()
            .right(px(16.))
            .bottom(px(8.))
            .w(px(320.))
            .rounded(px(14.))
            .border_1()
            .border_color(palette.line)
            .bg(palette.theme.surface)
            .shadow_lg()
            .occlude()
            .p_1()
            .child(heading(menu.title.clone(), palette))
            .when_some(grid, |el, grid| el.child(grid))
            .child(
                div()
                    .h(px(35.))
                    .px_2()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(palette.line)
                    .child(visual::icon(Icon::Search, 14., palette.subtle))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(launcher.action_input.clone()),
                    ),
            )
            .child(
                div()
                    .id("window-action-list")
                    .track_scroll(&menu.scroll)
                    .max_h(px(228.))
                    .overflow_y_scroll()
                    .when(rows.is_empty(), |el| {
                        el.child(heading("No matching actions", palette))
                    })
                    .children(
                        rows.into_iter()
                            .enumerate()
                            .map(|(index, (title, action))| {
                                let artwork = match action {
                                    MenuAction::Apply(operation) => {
                                        operation_tile(operation, 24., palette)
                                    }
                                    MenuAction::Layouts => {
                                        visual::tile(Icon::WindowLayout, 24., palette)
                                    }
                                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                                    MenuAction::Grid => {
                                        visual::tile(Icon::WindowLayout, 24., palette)
                                    }
                                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                                    MenuAction::SaveGrid => visual::tile(Icon::Copy, 24., palette),
                                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                                    MenuAction::SetPreference(_) => {
                                        visual::tile(Icon::Settings, 24., palette)
                                    }
                                    MenuAction::Displays => {
                                        visual::tile(Icon::WindowDisplay, 24., palette)
                                    }
                                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                                    MenuAction::WindowSettings => {
                                        visual::tile(Icon::Settings, 24., palette)
                                    }
                                    #[cfg(target_os = "linux")]
                                    MenuAction::Workspaces
                                    | MenuAction::SwitchWorkspaces
                                    | MenuAction::SwitchWorkspace(_) => {
                                        visual::tile(Icon::WindowMove, 24., palette)
                                    }
                                    #[cfg(windows)]
                                    MenuAction::Configure | MenuAction::Settings => {
                                        visual::tile(Icon::Settings, 24., palette)
                                    }
                                    #[cfg(windows)]
                                    MenuAction::Favorite => visual::tile(Icon::Pin, 24., palette),
                                    #[cfg(windows)]
                                    MenuAction::Duplicate => visual::tile(Icon::Copy, 24., palette),
                                    #[cfg(windows)]
                                    MenuAction::Geometry(_) => {
                                        visual::tile(Icon::WindowMove, 24., palette)
                                    }
                                    #[cfg(windows)]
                                    MenuAction::RunCommand => {
                                        visual::tile(Icon::Play, 24., palette)
                                    }
                                };
                                ListItem::new(("window-action", index))
                                    .selected(menu.selected == index)
                                    .accessibility_label(title.clone())
                                    .h(px(32.))
                                    .px(px(8.))
                                    .py(px(0.))
                                    .rounded(px(10.))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        if let Some(menu) = this.local.window_menu.as_mut() {
                                            menu.selected = index;
                                        }
                                        this.execute_feature_menu(window, cx);
                                    }))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(artwork)
                                            .child(
                                                div().w(px(258.)).truncate().text_sm().child(title),
                                            ),
                                    )
                            }),
                    ),
            ),
    )
    .with_priority(2)
    .into_any_element()
}
