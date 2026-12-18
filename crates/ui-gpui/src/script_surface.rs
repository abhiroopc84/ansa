//! Script command collection and output.

use crate::collection_surface as ui;
use crate::design::{Tokens, action_area, action_button, preview_column, split_layout, tile_box};
use crate::feature_mode::{FeatureMode, ScriptMenuAction, quote_arguments};
use crate::surface_actions::script_actions;
use crate::views::scripts::{ConsoleStream, ScriptRow, ScriptsMode};
use crate::visual::{Icon, Palette, chip};
use crate::*;
use gpui::{AnyElement, Div, FontWeight, SharedString, px};

pub(crate) fn body(launcher: &Launcher, palette: Palette, cx: &mut Context<Launcher>) -> Div {
    let tokens = Tokens::new(palette);
    let Some(FeatureMode::Scripts(mode)) = launcher.local.mode.as_ref() else {
        return div();
    };
    let body = if let Some(selected) = mode.selected_row() {
        let rows = mode.visible_rows().enumerate().map(|(index, row)| {
            let subtitle = row
                .description
                .lines()
                .next()
                .filter(|line| !line.is_empty())
                .unwrap_or(&row.program)
                .to_owned();
            let mut item = ui::feature_row(
                SharedString::from(format!("script-row:{index}")),
                selected.id == row.id,
                tile_box(Icon::Code, 28., tokens),
                row.name.clone(),
                subtitle,
                palette,
            )
            .on_click(cx.listener(
                move |this, event: &gpui::ClickEvent, window, cx| {
                    this.select_feature_row(index, cx);
                    this.focus_feature_search(window, cx);
                    if event.click_count() == 2 {
                        this.execute_primary(window, cx);
                    }
                    cx.notify();
                },
            ));
            if row.running {
                item = item.trailing(chip("Running", palette));
            } else if let Some(keyword) = row.keyword.as_ref() {
                item = item.trailing(ui::keyword_chip(keyword, tokens));
            }
            item.into_any_element()
        });
        let list = ui::list("Script Commands", &launcher.collection_scroll, rows);
        let actions = script_grid(launcher, tokens, cx);
        let right = preview_column(
            detail(
                selected,
                mode,
                &launcher.script_output_scroll,
                tokens,
                palette,
            ),
            actions,
        );
        split_layout(list, right, tokens.line).h_full().min_h_0()
    } else if let Some(state) = ui::library_state(launcher, false, palette) {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(state.flex_1())
    } else if mode.rows().is_empty() {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(ui::empty(
                result_presentation::feature(ansa_domain::SearchRole::Scripts).glyph,
                "No script commands yet",
                "Run your local scripts and commands directly from ANSA.",
                palette,
            ))
            .child(ui::create_button(launcher, false, palette, cx))
    } else {
        div().flex_1().min_h_0().flex().flex_col().child(ui::empty(
            Icon::Search,
            "No matching scripts",
            "Try a different name, keyword, or program.",
            palette,
        ))
    };
    body.relative()
        .when_some(launcher.local.script_menu, |el, selected| {
            el.child(ui::dismiss_actions_layer(cx))
                .child(actions(launcher, selected, palette, cx))
        })
}

fn script_grid(launcher: &Launcher, tokens: Tokens, cx: &mut Context<Launcher>) -> Option<Div> {
    let buttons: Vec<_> = script_actions(launcher)
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let action = item.action;
            action_button(
                ("script-grid-action", index),
                index,
                item.label,
                item.glyph,
                index == 0,
                item.danger,
                tokens,
                cx,
                cx.listener(move |this, _, window, cx| {
                    this.run_script_action(action, window, cx);
                }),
            )
        })
        .collect();
    (!buttons.is_empty()).then(|| action_area(tokens, buttons, cx))
}

fn detail(
    row: &ScriptRow,
    mode: &ScriptsMode,
    scroll: &gpui::ScrollHandle,
    tokens: Tokens,
    palette: Palette,
) -> Div {
    let run = mode.run_state();
    let owns_output = run.script_id.as_deref() == Some(&row.id);
    let status = if !owns_output {
        if mode.is_running() {
            "Another script is running".to_owned()
        } else {
            "Ready to run".to_owned()
        }
    } else if run.running {
        "Running".to_owned()
    } else if run.killed {
        "Cancelled".to_owned()
    } else if let Some(code) = run.last_exit {
        format!("Exit code {code}")
    } else if run.error.is_some() {
        "Runner error".to_owned()
    } else {
        "Finished".to_owned()
    };
    let command = std::iter::once(row.program.clone())
        .chain(row.args.iter().cloned())
        .collect::<Vec<_>>();
    let lines = mode.console().iter().filter(|_| owns_output);
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .border_b_1()
                .border_color(tokens.line)
                .px(px(20.))
                .py(px(11.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(visual::MONO)
                        .text_size(px(12.))
                        .text_color(tokens.muted)
                        .child(row.program.clone()),
                )
                .child(chip(status, palette)),
        )
        .child(
            div()
                .id("script-command-details")
                .flex_none()
                .max_h(px(156.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(10.))
                .px(px(20.))
                .py(px(12.))
                .when(!row.description.trim().is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .text_color(tokens.muted)
                            .child(row.description.clone()),
                    )
                })
                .child(
                    div()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(tokens.line)
                        .bg(tokens.bg)
                        .px(px(14.))
                        .py(px(10.))
                        .font_family(visual::MONO)
                        .text_size(px(12.5))
                        .line_height(px(20.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .text_color(tokens.ink)
                                .child(quote_arguments(&command)),
                        )
                        .when_some(row.cwd.as_ref(), |el, cwd| {
                            el.child(
                                div()
                                    .text_color(tokens.faint)
                                    .child(format!("# Working directory: {cwd}")),
                            )
                        })
                        .when_some(row.keyword.as_ref(), |el, keyword| {
                            el.child(
                                div()
                                    .text_color(tokens.faint)
                                    .child(format!("# Keyword: {keyword}")),
                            )
                        }),
                ),
        )
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .border_t_1()
                .border_color(tokens.line)
                .px(px(20.))
                .pt(px(10.))
                .pb(px(4.))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tokens.faint)
                        .child("Output"),
                ),
        )
        .child(
            div()
                .id(SharedString::from(format!("script-output:{}", row.id)))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .when(owns_output, |el| el.track_scroll(scroll))
                .bg(tokens.bg)
                .px(px(20.))
                .py(px(10.))
                .font_family(visual::MONO)
                .when(!owns_output || mode.console().is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(12.))
                            .text_color(tokens.faint)
                            .child("No output to display."),
                    )
                })
                .children(lines.map(|line| {
                    let color = match line.stream {
                        ConsoleStream::Stderr | ConsoleStream::Error => tokens.danger,
                        ConsoleStream::Info => tokens.faint,
                        ConsoleStream::Stdout => tokens.ink,
                    };
                    div()
                        .text_size(px(12.))
                        .line_height(px(19.))
                        .text_color(color)
                        .child(line.text.clone())
                })),
        )
}

fn actions(
    launcher: &Launcher,
    selected: usize,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let items = launcher
        .script_menu_items()
        .into_iter()
        .map(|(action, label)| {
            let glyph = crate::surface_actions::script_glyph(action);
            (label, glyph, action == ScriptMenuAction::Delete)
        });
    ui::actions(launcher, items, selected, palette, cx)
}
