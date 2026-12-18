//! Clipboard History surface rendering.
//!
//! Layout and interaction live here; capture, sealing, search and insertion stay
//! in `ansa-clipboard` and `feature_mode`. The surface reads only the bounded
//! projection already loaded by the shell, never the store on the render path.

use crate::design::{
    self, Tokens, action_area, action_button, empty_message, preview_column, split_layout, tile_box,
};
use crate::feature_mode::{FeatureMode, MAX_CLIPBOARD_PREVIEW_CHARS};
use crate::surface_actions::clipboard_actions;
use crate::views::clipboard::{
    ClipboardKind, ClipboardPreview, ClipboardRow, ClipboardTypeFilter, ImagePreview, copied_label,
    day_label,
};
use crate::*;
use gpui::{
    AnyElement, Div, Image as GpuiImage, ImageFormat as GpuiImageFormat, ObjectFit, deferred, img,
};
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::{FocusableExt as _, Sizable as _};

fn type_icon(kind: ClipboardKind) -> Icon {
    match kind {
        ClipboardKind::Text => {
            result_presentation::feature(ansa_domain::SearchRole::ClipboardText).glyph
        }
        ClipboardKind::Link => Icon::Link,
        ClipboardKind::Image => {
            result_presentation::feature(ansa_domain::SearchRole::ClipboardImage).glyph
        }
        ClipboardKind::Files => {
            result_presentation::feature(ansa_domain::SearchRole::ClipboardFiles).glyph
        }
    }
}

fn type_label(kind: ClipboardKind) -> &'static str {
    kind.label()
}

fn meta_row(label: impl Into<SharedString>, value: impl IntoElement, tokens: Tokens) -> Div {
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
                .child(label.into()),
        )
        .child(value)
}

fn meta_value(value: impl Into<SharedString>, tokens: Tokens) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(tokens.muted)
        .child(value.into())
}

/// The "All Types" dropdown shown at the right of the clipboard header.
pub(crate) fn header_dropdown(
    launcher: &Launcher,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> Div {
    let tokens = Tokens::new(palette);
    let filter = launcher
        .clipboard_type_filter()
        .unwrap_or(ClipboardTypeFilter::All);
    let open = launcher.clipboard_type_open();
    let variant = ButtonCustomVariant::new(cx)
        .color(if open {
            tokens.raised
        } else {
            tokens.bg.opacity(0.0)
        })
        .foreground(if open { tokens.ink } else { tokens.muted })
        .hover(tokens.raised)
        .hover_foreground(tokens.ink)
        .active(tokens.raised)
        .shadow(false);
    let button = Button::new("clipboard-type")
        .custom(variant)
        .small()
        .h(px(28.))
        .px(px(8.))
        .rounded(px(10.))
        .border_0()
        .bg(if open {
            tokens.raised
        } else {
            tokens.bg.opacity(0.0)
        })
        .text_color(if open { tokens.ink } else { tokens.muted })
        .text_size(px(12.))
        .cursor_pointer()
        .focus_ring(false)
        .tab_stop(false)
        .on_click(cx.listener(|this, _, _, cx| {
            this.toggle_clipboard_type_menu();
            cx.notify();
        }))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .text_size(px(12.))
                .text_color(if open { tokens.ink } else { tokens.muted })
                .child(icon(Icon::Layers, 14., tokens.faint))
                .child(filter.label())
                .child(icon(Icon::ChevronDown, 12., tokens.faint)),
        );
    let menu = div()
        .id("clipboard-type-menu")
        .absolute()
        .top(px(40.))
        .right_0()
        .w(px(168.))
        .rounded(px(12.))
        .border_1()
        .border_color(tokens.line_strong)
        .bg(tokens.surface)
        .p(px(4.))
        .occlude()
        .children(
            [
                ClipboardTypeFilter::All,
                ClipboardTypeFilter::Text,
                ClipboardTypeFilter::Link,
                ClipboardTypeFilter::Image,
                ClipboardTypeFilter::Files,
            ]
            .into_iter()
            .map(|candidate| {
                let selected = candidate == filter;
                ListItem::new(SharedString::from(format!(
                    "clipboard-type-{}",
                    candidate.label()
                )))
                .selected(selected)
                .h(px(30.))
                .px(px(10.))
                .py(px(0.))
                .rounded(px(10.))
                .text_size(px(12.5))
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_clipboard_type_filter(candidate, cx);
                    cx.notify();
                }))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(candidate.label())
                        .when(selected, |el| {
                            el.child(icon(Icon::Right, 12., tokens.accent))
                        }),
                )
            }),
        );

    div()
        .relative()
        .flex_none()
        .child(button)
        .when(open, |el| el.child(deferred(menu).with_priority(10)))
}

/// Full split body: grouped list on the left, preview + metadata + actions right.
pub(crate) fn body(
    launcher: &Launcher,
    palette: Palette,
    window: &mut Window,
    cx: &mut Context<Launcher>,
) -> Div {
    let tokens = Tokens::new(palette);
    let theme = palette.theme;
    let Some(FeatureMode::Clipboard(mode)) = launcher.local.mode.as_ref() else {
        return div();
    };
    let now = mode.now();
    let rows: Vec<ClipboardRow> = mode.visible_rows().cloned().collect();
    let selected_id = mode.selected().map(|row| row.id);
    let preview = mode.preview().cloned();
    let filter = mode.type_filter();
    let empty_hint = match filter {
        ClipboardTypeFilter::All => "Copy something in another application to start history.",
        ClipboardTypeFilter::Text => "No text entries yet.",
        ClipboardTypeFilter::Link => "No HTTP(S) link entries yet.",
        ClipboardTypeFilter::Image => "No compatible image entries yet.",
        ClipboardTypeFilter::Files => "No local file selections yet.",
    };

    let list = div()
        .id("clipboard-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .py(px(4.))
        .children({
            let mut children = Vec::new();
            let mut last_group: Option<String> = None;
            for (index, row) in rows.iter().enumerate() {
                let day = day_label(row.captured_at, now);
                let group = if row.pinned { "Pinned".to_owned() } else { day };
                if last_group.as_deref() != Some(group.as_str()) {
                    children.push(design::group_label(group.clone(), tokens).into_any_element());
                    last_group = Some(group);
                }
                let selected = selected_id == Some(row.id);
                let glyph = type_icon(row.kind);
                let subtitle = format!(
                    "{} · {}",
                    row.source
                        .as_ref()
                        .map_or("Unknown source", ansa_clipboard::SourceApp::name),
                    copied_label(row.captured_at, now)
                );
                let row_id = SharedString::from(format!("clipboard-row:{}", row.id));
                children.push(
                    div()
                        .id(SharedString::from(format!("clipboard-row-wrap:{}", row.id)))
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
                                    .bg(theme.accent),
                            )
                        })
                        .child(
                            ListItem::new(row_id)
                                .selected(selected)
                                .h(px(50.))
                                .w_full()
                                .px(px(12.))
                                .py(px(0.))
                                .rounded(px(12.))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.select_feature_row(index, cx);
                                    crate::compat::focus(
                                        window,
                                        &this.collection_input.focus_handle(cx),
                                        cx,
                                    );
                                    cx.notify();
                                }))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.))
                                        .child(tile_box(glyph, 28., tokens))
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
                                                        .child(row.label.clone()),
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
                                        .when(row.pinned, |el| {
                                            el.child(icon(Icon::Pin, 13., tokens.accent))
                                        }),
                                ),
                        )
                        .into_any_element(),
                );
            }
            children
        });

    let empty = rows
        .is_empty()
        .then(|| empty_message("No clipboard entries", empty_hint, tokens));

    let left = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .when_some(empty, |el, node| el.child(node))
        .when(!rows.is_empty(), |el| el.child(list));

    let preview_node = preview_and_metadata(launcher, preview.as_ref(), tokens, now, window, cx);

    let actions: Vec<_> = clipboard_actions(launcher)
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let action = item.action;
            action_button(
                ("clipboard-grid-action", index),
                index,
                item.label,
                item.glyph,
                index == 0,
                item.danger,
                tokens,
                cx,
                cx.listener(move |this, _, window, cx| {
                    this.run_clipboard_action(action, window, cx);
                }),
            )
        })
        .collect();
    let actions = (!actions.is_empty()).then(|| action_area(tokens, actions, cx));

    let right = preview_column(preview_node, actions)
        .relative()
        .when(launcher.clipboard_menu_open(), |el| {
            el.child(deferred(action_menu(launcher, palette, cx)).with_priority(11))
        });

    split_layout(left, right, tokens.line).min_h_0().h_full()
}

fn preview_and_metadata(
    launcher: &Launcher,
    preview: Option<&ClipboardPreview>,
    tokens: Tokens,
    now: u64,
    window: &mut Window,
    cx: &mut Context<Launcher>,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .child(preview_pane(preview, tokens)),
        )
        .child(information(launcher, preview, tokens, now, window, cx))
}

fn preview_pane(preview: Option<&ClipboardPreview>, tokens: Tokens) -> Div {
    let Some(preview) = preview else {
        return div()
            .flex_1()
            .min_h_0()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(tokens.muted)
                    .child("Select an entry to preview it"),
            );
    };
    let content: AnyElement = match preview.kind {
        ClipboardKind::Text | ClipboardKind::Files => div()
            .id("clipboard-text-preview")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .p(px(20.))
            .font_family(visual::MONO)
            .text_size(px(13.))
            .line_height(px(21.))
            .text_color(tokens.ink)
            .child(preview.text.clone())
            .into_any_element(),
        ClipboardKind::Link => {
            let link = preview.link.as_ref();
            let banner: AnyElement = if let Some(image) = link.and_then(|link| link.image.as_ref())
            {
                div()
                    .w_full()
                    .h(px(230.))
                    .overflow_hidden()
                    .rounded(px(16.))
                    .child(
                        img(std::sync::Arc::new(GpuiImage::from_bytes(
                            GpuiImageFormat::Png,
                            image.png.clone(),
                        )))
                        .size_full()
                        .rounded(px(16.))
                        .object_fit(ObjectFit::Cover),
                    )
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .h(px(150.))
                    .rounded(px(16.))
                    .bg(gpui::linear_gradient(
                        135.,
                        gpui::linear_color_stop(tokens.accent.opacity(0.30), 0.),
                        gpui::linear_color_stop(tokens.surface, 1.),
                    ))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(tile_box(Icon::Link, 40., tokens))
                    .into_any_element()
            };
            div()
                .id("clipboard-link-preview")
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_y_scroll()
                .p(px(16.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .rounded(px(16.))
                        .overflow_hidden()
                        .bg(tokens.surface)
                        .border_1()
                        .border_color(tokens.line)
                        .child(banner),
                )
                .into_any_element()
        }
        ClipboardKind::Image => {
            let content = match &preview.image {
                ImagePreview::Ready(image) => img(image.clone())
                    .max_w(px(440.))
                    .max_h(px(230.))
                    .object_fit(ObjectFit::Contain)
                    .rounded(px(12.))
                    .into_any_element(),
                ImagePreview::Pending => tile_box(Icon::Image, 48., tokens).into_any_element(),
                ImagePreview::Unavailable => div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(tile_box(Icon::Image, 48., tokens))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(tokens.muted)
                            .child("Image preview is unavailable."),
                    )
                    .into_any_element(),
            };
            div()
                .id("clipboard-image-preview")
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_y_scroll()
                .p(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .child(content)
                .into_any_element()
        }
    };
    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .min_w_0()
        .flex()
        .child(content)
}

/// Windows brokers own many clipboard offers without being the app the user
/// copied from. Showing their process name would be misleading, so the Source
/// row falls back to a generic icon unless a concrete app is known.
fn is_broker_source(name: &str) -> bool {
    [
        "RuntimeBroker",
        "dllhost",
        "svchost",
        "ApplicationFrameHost",
        "ShellExperienceHost",
        "CapturePicker",
        "StartMenuExperienceHost",
        "SearchHost",
        "LockApp",
    ]
    .iter()
    .any(|broker| name.eq_ignore_ascii_case(broker))
}

fn is_snipping_icon_match(source: &ansa_clipboard::SourceApp, entry: &AppEntry) -> bool {
    #[cfg(windows)]
    {
        if !ansa_clipboard::is_snipping_tool_source(source) {
            return false;
        }
        entry.title.eq_ignore_ascii_case("Snipping Tool")
            || entry.path.to_ascii_lowercase().contains("snippingtool")
            || entry.id.to_ascii_lowercase().contains("screensketch")
    }
    #[cfg(not(windows))]
    {
        let _ = (source, entry);
        false
    }
}

fn source_entry_matches(source: &ansa_clipboard::SourceApp, entry: &AppEntry) -> bool {
    #[cfg(target_os = "macos")]
    {
        entry
            .id
            .strip_prefix("app:mac-")
            .is_some_and(|id| id.eq_ignore_ascii_case(source.name()))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let path = entry.target.as_deref().unwrap_or(&entry.path);
        let Some(filename) = std::path::Path::new(path)
            .file_name()
            .and_then(|name| name.to_str())
        else {
            return false;
        };
        #[cfg(windows)]
        {
            std::path::Path::new(filename)
                .file_stem()
                .and_then(|name| name.to_str())
                .is_some_and(|stem| stem.eq_ignore_ascii_case(source.name()))
        }
        #[cfg(target_os = "linux")]
        {
            filename == source.name()
        }
        #[cfg(not(any(windows, target_os = "linux")))]
        {
            filename == source.name()
        }
    }
}

fn information(
    launcher: &Launcher,
    preview: Option<&ClipboardPreview>,
    tokens: Tokens,
    now: u64,
    window: &mut Window,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let mut rows: Vec<Div> = Vec::new();
    if let Some(preview) = preview {
        let source = preview.source.as_ref().filter(|source| {
            !is_broker_source(source.name()) || {
                #[cfg(windows)]
                {
                    ansa_clipboard::is_snipping_tool_source(source)
                }
                #[cfg(not(windows))]
                {
                    false
                }
            }
        });
        if let Some(source) = source {
            let mut matches = launcher.native_entries.iter().filter(|entry| {
                source_entry_matches(source, entry) || is_snipping_icon_match(source, entry)
            });
            let entry = matches
                .next()
                .filter(|first| matches.all(|other| other.target == first.target));
            #[cfg(windows)]
            let snipping = ansa_clipboard::is_snipping_tool_source(source);
            let name = entry.map_or(source.name(), |entry| entry.title.as_str());
            #[cfg(windows)]
            let name = if snipping { "Snipping Tool" } else { name };
            let icon_source = entry.and_then(|entry| entry.icon_source.clone());
            #[cfg(windows)]
            let icon_source = icon_source.or_else(|| ansa_clipboard::clipboard_source_icon(source));
            let artwork = crate::visual::inline_app_icon(
                icon_source.as_deref(),
                &launcher.data_dir.join("icons"),
                tokens.muted,
                window,
                cx,
            );
            rows.push(meta_row(
                "From",
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .justify_end()
                    .gap(px(6.))
                    .child(artwork)
                    .child(meta_value(name.to_owned(), tokens)),
                tokens,
            ));
        } else {
            rows.push(meta_row("From", icon(Icon::App, 16., tokens.muted), tokens));
        }
        rows.push(meta_row(
            "Type",
            meta_value(type_label(preview.kind), tokens),
            tokens,
        ));
        if preview.kind != ClipboardKind::Image {
            rows.push(meta_row(
                "Characters",
                meta_value(preview.characters.to_string(), tokens),
                tokens,
            ));
            rows.push(meta_row(
                "Words",
                meta_value(preview.words.to_string(), tokens),
                tokens,
            ));
        }
        if let Some((width, height)) = preview.dimensions {
            rows.push(meta_row(
                "Dimensions",
                meta_value(format!("{width}×{height}"), tokens),
                tokens,
            ));
        }
        if preview.kind == ClipboardKind::Link {
            let url = preview
                .url
                .clone()
                .unwrap_or_else(|| preview.text.lines().next().unwrap_or_default().to_owned());
            rows.push(meta_row("URL", meta_value(url, tokens), tokens));
        }
        if preview.copy_count > 1 {
            rows.push(meta_row(
                "Times copied",
                meta_value(preview.copy_count.to_string(), tokens),
                tokens,
            ));
            rows.push(meta_row(
                "Last copied",
                meta_value(copied_label(preview.last_copied_at, now), tokens),
                tokens,
            ));
            rows.push(meta_row(
                "First copied",
                meta_value(copied_label(preview.first_copied_at, now), tokens),
                tokens,
            ));
        } else {
            rows.push(meta_row(
                "Copied",
                meta_value(copied_label(preview.first_copied_at, now), tokens),
                tokens,
            ));
        }
        if preview.truncated {
            rows.push(meta_row(
                "Preview",
                meta_value(
                    format!("truncated at {MAX_CLIPBOARD_PREVIEW_CHARS} characters"),
                    tokens,
                ),
                tokens,
            ));
        }
    }

    div()
        .id("clipboard-information")
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .max_h(px(190.))
        .overflow_y_scroll()
        .border_t_1()
        .border_color(tokens.line)
        .px(px(24.))
        .py(px(12.))
        .when(rows.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(12.))
                    .text_color(tokens.faint)
                    .child("No entry selected"),
            )
        })
        .children(rows)
        .into_any_element()
}

fn action_menu(launcher: &Launcher, palette: Palette, cx: &mut Context<Launcher>) -> AnyElement {
    let tokens = Tokens::new(palette);
    let items = launcher.clipboard_menu_items();
    let selected = launcher.local.clipboard_menu.unwrap_or(0);
    div()
        .id("clipboard-actions")
        .key_context("Launcher")
        .absolute()
        .bottom(px(8.))
        .right(px(16.))
        .w(px(224.))
        .rounded(px(14.))
        .border_1()
        .border_color(tokens.line_strong)
        .bg(tokens.surface)
        .p(px(4.))
        .occlude()
        .child(
            div()
                .px(px(8.))
                .py(px(4.))
                .text_size(px(11.5))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(tokens.faint)
                .child("All actions"),
        )
        .children(
            items
                .into_iter()
                .enumerate()
                .map(|(index, (_action, label))| {
                    let selected = index == selected;
                    ListItem::new(SharedString::from(format!("clipboard-action:{index}")))
                        .selected(selected)
                        .h(px(32.))
                        .px(px(8.))
                        .py(px(0.))
                        .rounded(px(10.))
                        .text_size(px(13.))
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.local.clipboard_menu = Some(index);
                            this.execute_clipboard_menu(window, cx);
                            cx.notify();
                        }))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(label)
                                .when(selected, |el| {
                                    el.child(icon(Icon::Right, 12., tokens.accent))
                                }),
                        )
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::is_broker_source;

    #[test]
    fn only_known_windows_brokers_fall_back_to_the_generic_source_icon() {
        for name in ["RuntimeBroker", "ApplicationFrameHost", "CapturePicker"] {
            assert!(is_broker_source(name), "{name}");
        }
        for name in [
            "chrome",
            "Code",
            "SnippingTool",
            "explorer",
            "Microsoft.ScreenSketch_8wekyb3d8bbwe",
        ] {
            assert!(!is_broker_source(name), "{name}");
        }
    }
}
