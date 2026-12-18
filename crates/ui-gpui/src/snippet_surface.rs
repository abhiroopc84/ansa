//! Snippet collection and content preview.

use crate::collection_surface as ui;
use crate::design::{Tokens, action_area, action_button, preview_column, split_layout, tile_box};
use crate::feature_mode::{FeatureMode, SnippetMenuAction};
use crate::surface_actions::snippet_actions;
use crate::views::snippets::SnippetRow;
use crate::visual::{Icon, Palette, chip};
use crate::*;
use gpui::{AnyElement, Div, FontWeight, HighlightStyle, SharedString, StyledText, px};

pub(crate) fn body(launcher: &Launcher, palette: Palette, cx: &mut Context<Launcher>) -> Div {
    let tokens = Tokens::new(palette);
    let Some(FeatureMode::Snippets(mode)) = launcher.local.mode.as_ref() else {
        return div();
    };
    let body = if let Some(selected) = mode.selected_row() {
        let selected_index = mode.selected();
        let rows = mode.rows().iter().enumerate().map(|(index, row)| {
            let id = row.id.clone();
            let leading = row
                .keyword
                .as_ref()
                .map(|keyword| ui::keyword_chip(keyword, tokens))
                .unwrap_or_else(|| tile_box(Icon::Doc, 28., tokens));
            let subtitle = row.preview.replace('\n', " ");
            let mut item = ui::feature_row(
                SharedString::from(format!("snippet-row:{index}")),
                selected_index == index,
                leading,
                row.name.clone(),
                subtitle,
                palette,
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.select_feature_row(index, cx);
                this.focus_feature_search(window, cx);
                this.insert_snippet_and_close(&id, window, cx);
                cx.notify();
            }));
            if let Some(tag) = row.tags.first() {
                item = item.trailing(chip(tag.clone(), palette));
            }
            item.into_any_element()
        });
        let list = ui::list("Snippets", &launcher.collection_scroll, rows);
        let actions = snippet_grid(launcher, tokens, cx);
        let right = preview_column(preview(selected, tokens), actions);
        split_layout(list, right, tokens.line).h_full().min_h_0()
    } else if let Some(state) = ui::library_state(launcher, true, palette) {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(state.flex_1())
    } else if mode.all_rows().is_empty() {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .child(ui::empty(
                result_presentation::feature(ansa_domain::SearchRole::Snippets).glyph,
                "No snippets yet",
                "Save frequently used text, replies, signatures, and templates for instant access.",
                palette,
            ))
            .child(ui::create_button(launcher, true, palette, cx))
    } else {
        div().flex_1().min_h_0().flex().flex_col().child(ui::empty(
            Icon::Search,
            "No matching snippets",
            "Try a different name, keyword, or tag.",
            palette,
        ))
    };
    body.relative()
        .when_some(launcher.local.snippet_menu, |el, selected| {
            el.child(ui::dismiss_actions_layer(cx))
                .child(actions(launcher, selected, palette, cx))
        })
}

fn snippet_grid(launcher: &Launcher, tokens: Tokens, cx: &mut Context<Launcher>) -> Option<Div> {
    let buttons: Vec<_> = snippet_actions(launcher)
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let action = item.action;
            action_button(
                ("snippet-grid-action", index),
                index,
                item.label,
                item.glyph,
                index == 0,
                item.danger,
                tokens,
                cx,
                cx.listener(move |this, _, window, cx| {
                    this.run_snippet_action(action, window, cx);
                }),
            )
        })
        .collect();
    (!buttons.is_empty()).then(|| action_area(tokens, buttons, cx))
}

fn meta_row(label: &'static str, value: impl IntoElement, tokens: Tokens) -> Div {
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
        .child(value)
}

fn preview(row: &SnippetRow, tokens: Tokens) -> Div {
    let body = &row.body;
    let lines = body.split('\n').count();
    let characters = body.chars().count();
    let highlighted = placeholder_text(body, tokens);
    let mut meta = div()
        .w_full()
        .flex_none()
        .border_t_1()
        .border_color(tokens.line)
        .px(px(24.))
        .py(px(12.))
        .flex()
        .flex_col()
        .child(meta_row(
            "Expands when you type",
            div()
                .font_family(visual::MONO)
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(tokens.ink)
                .child(row.keyword.clone().unwrap_or_else(|| "—".into())),
            tokens,
        ))
        .child(meta_row(
            "Content",
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(tokens.muted)
                .child(format!("{lines} line(s) · {characters} characters")),
            tokens,
        ));
    if !row.tags.is_empty() {
        meta = meta.child(meta_row(
            "Tags",
            div()
                .flex()
                .min_w_0()
                .gap(px(4.))
                .overflow_hidden()
                .children(row.tags.iter().map(|tag| {
                    div()
                        .h(px(22.))
                        .px(px(7.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .rounded(px(10.))
                        .border_1()
                        .border_color(tokens.accent.opacity(0.18))
                        .bg(tokens.accent_soft)
                        .font_family(visual::MONO)
                        .text_size(px(11.))
                        .text_color(tokens.ink)
                        .child(tag.clone())
                })),
            tokens,
        ));
    }
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .id(SharedString::from(format!("snippet-preview:{}", row.id)))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(24.))
                .child(
                    div()
                        .text_size(px(18.))
                        .line_height(px(24.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens.ink)
                        .truncate()
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .mt(px(16.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(tokens.line)
                        .bg(tokens.bg)
                        .p(px(16.))
                        .font_family(visual::MONO)
                        .text_size(px(13.))
                        .line_height(px(21.))
                        .text_color(tokens.ink)
                        .child(highlighted),
                ),
        )
        .child(meta)
}

fn placeholder_text(body: &str, tokens: Tokens) -> StyledText {
    let mut ranges = Vec::new();
    let bytes = body.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'{'
            && let Some(offset) = body[index + 1..].find('}')
        {
            let end = index + 1 + offset + 1;
            if end <= body.len() {
                ranges.push(index..end);
                index = end;
                continue;
            }
        }
        index += 1;
    }
    if ranges.is_empty() {
        return StyledText::new(body.to_owned());
    }
    let style = HighlightStyle {
        color: Some(tokens.ink),
        background_color: Some(tokens.accent_soft),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    StyledText::new(body.to_owned()).with_highlights(
        ranges
            .into_iter()
            .map(|range| (range, style))
            .collect::<Vec<_>>(),
    )
}

fn actions(
    launcher: &Launcher,
    selected: usize,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let items = launcher
        .snippet_menu_items()
        .into_iter()
        .map(|(action, label)| {
            let glyph = crate::surface_actions::snippet_glyph(action);
            (label, glyph, action == SnippetMenuAction::Delete)
        });
    ui::actions(launcher, items, selected, palette, cx)
}
