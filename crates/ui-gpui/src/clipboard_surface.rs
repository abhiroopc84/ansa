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

struct DragGhost;

impl gpui::Render for DragGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
    }
}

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
        ClipboardKind::Color => Icon::Layers,
        ClipboardKind::Email => Icon::Doc,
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
        .children(ClipboardTypeFilter::ALL.into_iter().map(|candidate| {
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
        }));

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
    if launcher.local.clipboard_confirm.is_some() {
        return div()
            .size_full()
            .min_h_0()
            .child(confirm_overlay(launcher, palette, cx));
    }
    if launcher.local.clipboard_edit.is_some() {
        return div()
            .size_full()
            .min_h_0()
            .child(editor_overlay(launcher, palette, window, cx));
    }
    let now = mode.now();
    let rows: Vec<ClipboardRow> = mode.visible_rows().cloned().collect();
    let selected_id = mode.selected().map(|row| row.id);
    let preview = mode.preview().cloned();
    let filter = mode.type_filter();
    let empty_hint = filter.empty_hint();

    let list = div()
        .id("clipboard-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .py(px(4.))
        .children({
            let mut children = Vec::new();
            let mut last_group: Option<String> = None;
            let mut pinned_ordinal = 0usize;
            for (index, row) in rows.iter().enumerate() {
                if row.pinned {
                    pinned_ordinal += 1;
                }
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
                let drag_paths = launcher
                    .local
                    .clipboard_drag_paths
                    .get(&row.id)
                    .cloned()
                    .unwrap_or_default();
                children.push(
                    div()
                        .id(SharedString::from(format!("clipboard-row-wrap:{}", row.id)))
                        .relative()
                        .w_full()
                        .px(px(8.))
                        // GPUI 0.3 only exposes native file payloads
                        // (ExternalDragPayload::Files). File and image rows drag
                        // as files; text rows remain copy/select based until a
                        // platform-native text drag source is added.
                        .when(!drag_paths.is_empty(), |el| {
                            el.on_drag(drag_paths.clone(), |_, _, _, cx| cx.new(|_| DragGhost))
                                .external_drag_payload(
                                    |paths: &Vec<(std::path::PathBuf, bool)>, _, _| {
                                        Some(gpui::ExternalDragPayload::Files(
                                            gpui::FileDragPaths::new(paths.clone()),
                                        ))
                                    },
                                )
                        })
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
                                            el.child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.))
                                                    .child(icon(Icon::Pin, 13., tokens.accent))
                                                    .when(pinned_ordinal <= 9, |el| {
                                                        el.child(
                                                            div()
                                                                .px(px(4.))
                                                                .rounded(px(5.))
                                                                .border_1()
                                                                .border_color(tokens.line_strong)
                                                                .font_family(visual::MONO)
                                                                .text_size(px(10.))
                                                                .text_color(tokens.muted)
                                                                .child(format!(
                                                                    "Ctrl+Alt+{pinned_ordinal}"
                                                                )),
                                                        )
                                                    }),
                                            )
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
    let _ = launcher.local.clipboard_image_expanded;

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
                .child(preview_pane(
                    preview,
                    tokens,
                    launcher.local.clipboard_image_expanded,
                )),
        )
        .child(information(launcher, preview, tokens, now, window, cx))
}

fn preview_pane(preview: Option<&ClipboardPreview>, tokens: Tokens, expanded_image: bool) -> Div {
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
        ClipboardKind::Color => {
            let color = preview.color.unwrap_or(ansa_clipboard::RgbaColor {
                red: 0,
                green: 0,
                blue: 0,
                alpha: 255,
            });
            let packed = ((color.red as u32) << 24)
                | ((color.green as u32) << 16)
                | ((color.blue as u32) << 8)
                | u32::from(color.alpha);
            div()
                .id("clipboard-color-preview")
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .p(px(20.))
                .child(
                    div()
                        .w(px(180.))
                        .h(px(180.))
                        .rounded(px(20.))
                        .border_1()
                        .border_color(tokens.line_strong)
                        .bg(gpui::rgba(packed)),
                )
                .child(
                    div()
                        .font_family(visual::MONO)
                        .text_size(px(13.))
                        .text_color(tokens.ink)
                        .child(color.hex()),
                )
                .child(
                    div()
                        .font_family(visual::MONO)
                        .text_size(px(12.))
                        .text_color(tokens.muted)
                        .child(preview.text.clone()),
                )
                .into_any_element()
        }
        ClipboardKind::Files => {
            if preview.files.is_empty() {
                div()
                    .id("clipboard-text-preview")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .p(px(20.))
                    .font_family(visual::MONO)
                    .text_size(px(13.))
                    .line_height(px(21.))
                    .text_color(tokens.ink)
                    .child(preview.text.clone())
                    .into_any_element()
            } else {
                div()
                    .id("clipboard-files-preview")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .p(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(preview.files.iter().map(|file| {
                        div()
                            .w_full()
                            .rounded(px(10.))
                            .border_1()
                            .border_color(tokens.line)
                            .bg(tokens.surface)
                            .px(px(10.))
                            .py(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex_none()
                                    .px(px(6.))
                                    .py(px(2.))
                                    .rounded(px(6.))
                                    .bg(tokens.raised)
                                    .font_family(visual::MONO)
                                    .text_size(px(10.5))
                                    .text_color(tokens.muted)
                                    .child(file.kind),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .truncate()
                                            .font_family(visual::MONO)
                                            .text_size(px(12.))
                                            .text_color(tokens.ink)
                                            .child(file.path.clone()),
                                    )
                                    .when(!file.exists, |el| {
                                        el.child(
                                            div()
                                                .text_size(px(11.5))
                                                .text_color(tokens.accent)
                                                .child("File is no longer available"),
                                        )
                                    }),
                            )
                    }))
                    .into_any_element()
            }
        }
        ClipboardKind::Text | ClipboardKind::Email => div()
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
                    .max_w(px(if expanded_image { 900. } else { 440. }))
                    .max_h(px(if expanded_image { 520. } else { 230. }))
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

fn confirm_overlay(
    launcher: &Launcher,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let tokens = Tokens::new(palette);
    let Some(kind) = launcher.local.clipboard_confirm else {
        return div().into_any_element();
    };
    let (title, detail, confirm_label) = match kind {
        crate::feature_mode::ClipboardConfirm::ClearHistory => (
            "Clear clipboard history?",
            "Removes every unpinned entry. Pinned entries and their order are kept.",
            "Clear History",
        ),
        crate::feature_mode::ClipboardConfirm::DeleteAll => (
            "Delete all clipboard entries?",
            "Removes every entry, including pinned entries, and their encrypted payloads.",
            "Delete All",
        ),
    };
    div()
        .id("clipboard-confirm-overlay")
        .size_full()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(tokens.bg.opacity(0.72))
        .occlude()
        .child(
            div()
                .w(px(420.))
                .rounded(px(18.))
                .border_1()
                .border_color(tokens.line_strong)
                .bg(tokens.surface)
                .p(px(22.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(tokens.ink)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .line_height(px(20.))
                        .text_color(tokens.muted)
                        .child(detail),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            crate::launcher_view::control("clipboard-confirm-cancel", palette, cx)
                                .h(px(32.))
                                .px(px(12.))
                                .rounded(px(10.))
                                .cursor_pointer()
                                .child("Cancel (Esc)")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_clipboard_action(false, cx);
                                })),
                        )
                        .child(
                            crate::launcher_view::control("clipboard-confirm-ok", palette, cx)
                                .h(px(32.))
                                .px(px(12.))
                                .rounded(px(10.))
                                .cursor_pointer()
                                .child(format!("{confirm_label} (Enter)"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_clipboard_action(true, cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn editor_overlay(
    launcher: &Launcher,
    palette: Palette,
    window: &mut Window,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let _ = window;
    let tokens = Tokens::new(palette);
    let text = launcher.clipboard_edit_text(cx);
    let count = text.chars().count();
    let limit = ansa_clipboard::MAX_EDIT_TEXT_CHARS;
    let error = launcher
        .local
        .clipboard_edit
        .as_ref()
        .and_then(|edit| edit.error.clone());
    let input = launcher.form_inputs.get(6).cloned();
    div()
        .id("clipboard-editor")
        .key_context("Launcher")
        .size_full()
        .flex()
        .flex_col()
        .p(px(20.))
        .gap(px(12.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(tokens.ink)
                        .child("Edit Clipboard Entry"),
                )
                .child(
                    div()
                        .font_family(visual::MONO)
                        .text_size(px(11.5))
                        .text_color(if count > limit {
                            tokens.accent
                        } else {
                            tokens.muted
                        })
                        .child(format!("{count} / {limit} characters")),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .rounded(px(14.))
                .border_1()
                .border_color(tokens.line_strong)
                .bg(tokens.bg)
                .p(px(8.))
                .when_some(input, |el, input| el.child(input)),
        )
        .when_some(error, |el, error| {
            el.child(
                div()
                    .text_size(px(12.))
                    .text_color(tokens.accent)
                    .child(error),
            )
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .font_family(visual::MONO)
                        .text_size(px(11.5))
                        .text_color(tokens.faint)
                        .child("Enter newline  ·  Ctrl+Enter save  ·  Esc cancel"),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            crate::launcher_view::control("clipboard-edit-cancel", palette, cx)
                                .h(px(32.))
                                .px(px(12.))
                                .rounded(px(10.))
                                .cursor_pointer()
                                .child("Cancel")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.cancel_clipboard_editor(window, cx);
                                })),
                        )
                        .child(
                            crate::launcher_view::control("clipboard-edit-save", palette, cx)
                                .h(px(32.))
                                .px(px(12.))
                                .rounded(px(10.))
                                .cursor_pointer()
                                .child("Save (Ctrl+Enter)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.save_clipboard_editor(window, cx);
                                })),
                        ),
                ),
        )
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
