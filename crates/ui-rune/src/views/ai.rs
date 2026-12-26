//! AI surfaces: Quick AI in the palette, AI Chat window and Quick Action
//! preview panel.

use ansa_ai::chat::{Chat, ToolCallStatus, group_by_day};
use ansa_ai::config::{McpTrust, TranslateEngine};
use ansa_ai::markdown::{Block, Inline, parse_markdown};
use ansa_ai::quick_actions::{DiffSegment, QuickActionPanel};
use rune::{
    Color, Cursor, Cx, El, ScrollSpec, TextStyle, col, el, icon, row, spacer, text, text_input,
};

use super::centered_icon;
use crate::Launcher;
use crate::ai::{self, QuickMenu};
use crate::icons::Icon;
use crate::platform_ui;
use crate::theme::{
    CARD_RADIUS, CHIP_RADIUS, CLEAR, CONTROL_RADIUS, FLOATING_FOOTER_CLEARANCE,
    FLOATING_FOOTER_INSET, ROW_RADIUS, Theme,
};

pub(crate) fn sans(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

pub(crate) fn mono(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).mono()
}

pub(crate) fn keycap(label: &str, t: &Theme) -> El {
    row()
        .h(20.0)
        .min_w(20.0)
        .px(5.0)
        .center()
        .radius(6.0)
        .fill(t.surface_raised)
        .border(1.0, t.border)
        .child(
            text(label.to_owned())
                .font(mono(10.0, 500.0))
                .color(t.muted_text),
        )
}

pub(crate) fn button<F>(key: impl Into<String>, label: &str, primary: bool, t: &Theme, f: F) -> El
where
    F: Fn(&mut Launcher, &mut rune::Tx) + 'static,
{
    row()
        .key(key.into())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .hit()
        .h(30.0)
        .px(10.0)
        .center()
        .radius(CONTROL_RADIUS)
        .fill(if primary { t.accent_fill() } else { t.tile })
        .border(1.0, if primary { CLEAR } else { t.border })
        .hover(if primary { t.accent_strong } else { t.hover })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut rune::Tx| f(s, tx))
        .child(
            text(label.to_owned())
                .font(sans(12.0, 600.0))
                .color(if primary { t.on_accent } else { t.text }),
        )
}

fn paragraph_el(inlines: Vec<Inline>, t: &Theme, base_size: f32) -> El {
    let inline_el = |inline: Inline| -> El {
        match inline {
            Inline::Text(value) => text(value)
                .font(sans(base_size, 450.0).lh(20.0))
                .color(t.text),
            Inline::Bold(value) => text(value)
                .font(sans(base_size, 680.0).lh(20.0))
                .color(t.text),
            Inline::Italic(value) => text(value)
                .font(sans(base_size, 450.0).lh(20.0))
                .color(t.muted_text),
            Inline::Code(value) => row()
                .px(4.0)
                .py(1.0)
                .radius(5.0)
                .fill(t.tile)
                .child(text(value).font(mono(base_size - 1.0, 500.0)).color(t.text)),
            Inline::Link { text: label, .. } => text(format!("{label} ↗"))
                .font(sans(base_size, 550.0).lh(20.0))
                .color(t.muted_text),
            Inline::Math(value) => row()
                .px(5.0)
                .py(1.0)
                .radius(5.0)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(text(value).font(mono(base_size - 0.5, 500.0)).color(t.text)),
            Inline::LineBreak => text(" ").font(sans(base_size, 450.0)),
        }
    };
    let mut line = row().w_full().flex_wrap().items_center().gap(2.0);
    for inline in inlines {
        line = line.child(inline_el(inline));
    }
    line
}

/// Render a Markdown + LaTeX reply as Rune elements.
pub(crate) fn markdown_el(source: &str, t: &Theme, base_size: f32) -> El {
    let mut container = col().w_full().gap(6.0);
    for block in parse_markdown(source) {
        let child = match block {
            Block::Paragraph(inlines) => paragraph_el(inlines, t, base_size),
            Block::Heading { level, content } => {
                let size = match level {
                    1 => base_size + 5.0,
                    2 => base_size + 3.0,
                    3 => base_size + 1.5,
                    _ => base_size + 0.5,
                };
                paragraph_el(content, t, size)
            }
            Block::MathBlock(math) => row()
                .w_full()
                .px(10.0)
                .py(8.0)
                .radius(8.0)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(
                    text(math)
                        .font(mono(base_size - 0.5, 500.0))
                        .color(t.text)
                        .wrap(),
                ),
            Block::CodeBlock { language, code } => col()
                .w_full()
                .padding(10.0)
                .gap(4.0)
                .radius(8.0)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(
                    text(language.unwrap_or_else(|| "code".to_owned()))
                        .font(mono(10.0, 500.0))
                        .color(t.faint),
                )
                .child(
                    text(code)
                        .font(mono(base_size - 1.0, 450.0).lh(18.0))
                        .color(t.text)
                        .wrap(),
                ),
            Block::List { ordered, items } => {
                let mut list = col().w_full().gap(4.0).pl(6.0);
                for (index, item) in items.into_iter().enumerate() {
                    let marker = if ordered {
                        format!("{}.", index + 1)
                    } else {
                        "•".to_owned()
                    };
                    list = list.child(
                        row()
                            .w_full()
                            .items_start()
                            .gap(6.0)
                            .child(
                                text(marker)
                                    .font(mono(base_size - 1.0, 500.0))
                                    .color(t.muted_text),
                            )
                            .child(paragraph_el(item, t, base_size).grow(1.0)),
                    );
                }
                list
            }
            Block::Quote(inlines) => row()
                .w_full()
                .pl(10.0)
                .py(2.0)
                .border_sides([0.0, 0.0, 0.0, 2.0], t.border_strong)
                .border_layout()
                .child(paragraph_el(inlines, t, base_size)),
            Block::Rule => el().w_full().h(1.0).fill(t.border),
        };
        container = container.child(child);
    }
    container
}

fn link_source_list(source: &str, t: &Theme) -> Option<El> {
    let links = ansa_ai::markdown::link_sources(source);
    if links.is_empty() {
        return None;
    }
    let mut list = col().w_full().gap(2.0).pt(2.0);
    for (index, link) in links.into_iter().enumerate().take(8) {
        list = list.child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(
                    text(format!("{}", index + 1))
                        .font(mono(10.0, 500.0))
                        .color(t.faint),
                )
                .child(
                    text(format!("{} — {}", link.label, link.url))
                        .font(mono(10.5, 450.0))
                        .color(t.muted_text)
                        .truncate()
                        .grow(1.0),
                ),
        );
    }
    Some(
        col()
            .w_full()
            .gap(3.0)
            .pt(4.0)
            .child(
                text("Links in this reply")
                    .font(mono(10.0, 500.0))
                    .color(t.faint),
            )
            .child(list),
    )
}

fn compact_attach_metadata(name: &str, kind: &str, size: usize) -> String {
    let size_label = if size >= 1024 * 1024 {
        format!("{:.1} MB", size as f64 / (1024.0 * 1024.0))
    } else if size >= 1024 {
        format!("{:.0} KB", size as f64 / 1024.0)
    } else {
        format!("{size} B")
    };
    format!("{name} · {kind} · {size_label}")
}

fn tool_status_label(status: ToolCallStatus) -> &'static str {
    match status {
        ToolCallStatus::PendingApproval => "needs approval",
        ToolCallStatus::Running => "running…",
        ToolCallStatus::Succeeded => "done",
        ToolCallStatus::Failed => "failed",
        ToolCallStatus::Denied => "denied",
    }
}

fn render_tool_rows(
    records: &[ansa_ai::chat::ToolCallRecord],
    t: &Theme,
    streaming: bool,
) -> Option<El> {
    if records.is_empty() {
        return None;
    }
    let mut list = col().w_full().gap(4.0).pt(4.0);
    for record in records {
        let (glyph, color) = match record.status {
            ToolCallStatus::Succeeded => (Icon::CheckList, t.muted_text),
            ToolCallStatus::Failed | ToolCallStatus::Denied => (Icon::Warning, t.danger),
            ToolCallStatus::Running | ToolCallStatus::PendingApproval => (Icon::Refresh, t.text),
        };
        let spinner = if streaming && matches!(record.status, ToolCallStatus::Running) {
            " ◌"
        } else {
            ""
        };
        list = list.child(
            row()
                .w_full()
                .px(8.0)
                .py(5.0)
                .gap(6.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(icon(glyph.rune(), 13.0).color(color))
                .child(
                    text(format!(
                        "{}.{} · {}{}",
                        record.server,
                        record.tool,
                        tool_status_label(record.status),
                        spinner
                    ))
                    .font(mono(10.5, 500.0))
                    .color(color)
                    .grow(1.0)
                    .truncate(),
                )
                .child(
                    text(
                        record
                            .summary
                            .clone()
                            .unwrap_or_default()
                            .chars()
                            .take(60)
                            .collect::<String>(),
                    )
                    .font(mono(10.0, 450.0))
                    .color(t.muted_text)
                    .truncate()
                    .max_w(180.0),
                ),
        );
    }
    Some(list)
}

fn source_rows(sources: &[ansa_ai::chat::SourceCitation], t: &Theme) -> Option<El> {
    if sources.is_empty() {
        return None;
    }
    let mut list = col().w_full().gap(2.0).pt(4.0);
    for source in sources {
        list = list.child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(
                    text(format!("[{}]", source.index))
                        .font(mono(10.0, 500.0))
                        .color(t.muted_text),
                )
                .child(
                    text(format!("{} — {}", source.title, source.url))
                        .font(mono(10.0, 450.0))
                        .color(t.muted_text)
                        .truncate()
                        .grow(1.0),
                ),
        );
    }
    Some(
        col()
            .w_full()
            .gap(2.0)
            .child(text("Sources").font(mono(10.0, 500.0)).color(t.faint))
            .child(list),
    )
}

fn message_block(
    message: &ansa_ai::chat::Message,
    t: &Theme,
    streaming: bool,
    is_last: bool,
) -> El {
    let mut col_block = col().w_full().gap(4.0);
    let mut header = row().w_full().gap(6.0).items_center().child(
        text(match message.role {
            ansa_ai::chat::Role::User => "You",
            ansa_ai::chat::Role::Assistant => "Assistant",
        })
        .font(sans(11.0, 600.0))
        .color(t.muted_text),
    );
    if let Some(model) = &message.model {
        header = header.child(text(model.clone()).font(mono(9.5, 450.0)).color(t.faint));
    }
    if !message.attachments.is_empty() {
        header = header.child(
            text(format!("{} attachment(s)", message.attachments.len()))
                .font(mono(9.5, 450.0))
                .color(t.faint),
        );
    }
    col_block = col_block.child(header);
    if let Some(reasoning) = message
        .reasoning
        .as_ref()
        .filter(|value| !value.trim().is_empty())
    {
        col_block = col_block.child(
            col()
                .w_full()
                .px(8.0)
                .py(5.0)
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .child(
                    text(format!(
                        "Reasoning: {}",
                        reasoning.chars().take(600).collect::<String>()
                    ))
                    .font(sans(11.0, 450.0))
                    .color(t.muted_text)
                    .wrap(),
                ),
        );
    }
    let mut body_text = message.content.clone();
    if streaming && is_last {
        body_text.push('▍');
    }
    if message.role == ansa_ai::chat::Role::User {
        let mut bubble = col().w_full().gap(4.0);
        if !body_text.trim().is_empty() {
            bubble = bubble.child(
                text(body_text.clone())
                    .font(sans(13.5, 450.0).lh(20.0))
                    .color(t.text)
                    .wrap(),
            );
        }
        for attachment in &message.attachments {
            bubble = bubble.child(
                row()
                    .px(6.0)
                    .py(2.0)
                    .radius(6.0)
                    .fill(t.surface_raised)
                    .child(
                        text(format!(
                            "Attachment: {} · {}",
                            attachment.name, attachment.kind
                        ))
                        .font(mono(10.0, 500.0))
                        .color(t.muted_text),
                    ),
            );
        }
        col_block = col_block.child(
            row().w_full().justify_end().child(
                col()
                    .max_w(620.0)
                    .padding(10.0)
                    .gap(4.0)
                    .radius(12.0)
                    .fill(t.field)
                    .border(1.0, t.border)
                    .child(bubble),
            ),
        );
    } else {
        if !message.content.trim().is_empty() {
            col_block = col_block.child(markdown_el(&message.content, t, 13.5));
        }
        if let Some(links) = link_source_list(&message.content, t) {
            col_block = col_block.child(links);
        }
        if let Some(tools) = render_tool_rows(&message.tool_calls, t, streaming && is_last) {
            col_block = col_block.child(tools);
        }
        if let Some(sources) = source_rows(&message.sources, t) {
            col_block = col_block.child(sources);
        }
        if let Some(error) = &message.error {
            col_block = col_block.child(
                text(format!("Error: {error}"))
                    .font(sans(11.5, 500.0))
                    .color(t.danger)
                    .wrap(),
            );
        }
        col_block = col_block.child(el().w_full().h(1.0).fill(t.border));
    }
    col_block
}

// --- Quick AI surface (palette) ----------------------------------------------

pub(crate) fn quick_ai_surface(s: &Launcher, t: &Theme, scale: f32) -> El {
    let quick = &s.ai.quick;
    let chat = &quick.chat;
    let mut pane = col()
        .key("quick-ai")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(10.0);

    let model_label = s
        .ai_resolve_chat_model(chat)
        .map(|(provider, model, _)| format!("{} · {}", provider.name, model.label))
        .unwrap_or_else(|| "No model".to_owned());
    let meter = chat.context_meter(&s.ai.config, 0);
    let mut top = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .child(
            row()
                .key("ai-model-chip")
                .role("button")
                .label("Switch model")
                .focusable(true)
                .hit()
                .h(26.0)
                .px(9.0)
                .gap(5.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut rune::Tx| {
                    ai::toggle_quick_menu(s, Some(QuickMenu::Model));
                })
                .child(centered_icon(Icon::Layers, 26.0, 12.0, t.muted_text, scale))
                .child(
                    text(model_label)
                        .font(sans(11.0, 500.0))
                        .color(t.text)
                        .truncate()
                        .max_w(230.0),
                ),
        )
        .child(
            row()
                .key("ai-reasoning-chip")
                .role("button")
                .label("Reasoning effort")
                .focusable(true)
                .hit()
                .h(26.0)
                .px(9.0)
                .gap(4.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut rune::Tx| {
                    ai::toggle_quick_menu(s, Some(QuickMenu::Reasoning));
                })
                .child(
                    text(format!("Reasoning: {}", quick.reasoning.label()))
                        .font(mono(10.0, 500.0))
                        .color(t.muted_text),
                ),
        )
        .child(
            row()
                .key("ai-web-chip")
                .role("button")
                .label("Toggle web search")
                .focusable(true)
                .hit()
                .h(26.0)
                .px(9.0)
                .gap(4.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(if s.ai.config.web_search {
                    t.selected(s.glass)
                } else {
                    CLEAR
                })
                .border(
                    1.0,
                    if s.ai.config.web_search {
                        t.border_strong
                    } else {
                        t.border
                    },
                )
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut rune::Tx| s.ai_toggle_web_search())
                .child(centered_icon(Icon::Search, 26.0, 12.0, t.muted_text, scale))
                .child(
                    text(if s.ai.config.web_search {
                        "Web search on"
                    } else {
                        "Web search off"
                    })
                    .font(mono(10.0, 500.0))
                    .color(t.muted_text),
                ),
        )
        .child(spacer())
        .child(text(meter.label()).font(mono(10.0, 450.0)).color(t.faint));
    top = top.child(
        row()
            .key("ai-plus")
            .role("button")
            .label("Attachments and web search")
            .focusable(true)
            .hit()
            .size(26.0, 26.0)
            .center()
            .radius(CHIP_RADIUS)
            .fill(t.tile)
            .border(1.0, t.border)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|s: &mut Launcher, _tx: &mut rune::Tx| {
                ai::toggle_quick_menu(s, Some(QuickMenu::Plus));
            })
            .child(centered_icon(Icon::Plus, 26.0, 13.0, t.muted_text, scale)),
    );
    pane = pane.child(top);

    let mut messages = col()
        .key("ai-messages")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0)
        .scroll(ScrollSpec { stick_bottom: true });
    if chat.messages.is_empty() {
        messages = messages.child(
            col()
                .w_full()
                .grow(1.0)
                .center()
                .gap(6.0)
                .child(text("Ask AI anything").font(sans(16.0, 600.0)).color(t.text))
                .child(
                    text(format!(
                        "Type a message and press {} or Tab to send. Paste images or files, or use + to attach. Esc closes Quick AI.",
                        platform_ui::enter_key()
                    ))
                        .font(sans(12.0, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        );
    } else {
        let message_count = chat.messages.len();
        for (index, message) in chat.messages.iter().enumerate() {
            let is_last = index + 1 == message_count;
            let streaming_here = quick.stream.streaming && is_last;
            messages = messages.child(message_block(message, t, streaming_here, is_last));
        }
    }
    if let Some(trace) = &quick.stream.search_trace {
        messages = messages.child(
            row()
                .w_full()
                .px(8.0)
                .py(4.0)
                .gap(6.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .child(icon(Icon::Search.rune(), 12.0).color(t.muted_text))
                .child(
                    text(format!(
                        "Web search trace: “{}” · {} result(s)",
                        trace.query,
                        trace.results.len()
                    ))
                    .font(mono(10.0, 500.0))
                    .color(t.muted_text)
                    .truncate()
                    .grow(1.0),
                ),
        );
    }
    if let Some(status) = quick
        .stream
        .status
        .as_ref()
        .filter(|_| quick.stream.streaming)
    {
        messages = messages.child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(el().size(6.0, 6.0).radius(3.0).fill(t.muted_text))
                .child(
                    text(status.clone())
                        .font(sans(11.0, 500.0))
                        .color(t.muted_text),
                ),
        );
    }
    pane = pane.child(messages);

    if let Some(error) = &quick.error {
        pane = pane.child(
            row()
                .w_full()
                .px(10.0)
                .py(7.0)
                .radius(CHIP_RADIUS)
                .fill(t.danger.alpha(0.12))
                .border(1.0, t.danger.alpha(0.4))
                .child(
                    text(error.clone())
                        .font(sans(11.5, 500.0))
                        .color(t.danger)
                        .wrap(),
                ),
        );
    }
    if let Some(notice) = &quick.notice {
        pane = pane.child(
            row()
                .w_full()
                .px(10.0)
                .py(5.0)
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .child(
                    text(notice.clone())
                        .font(mono(10.5, 500.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        );
    }

    if !quick.attachments.is_empty() {
        let mut pills = row().w_full().gap(6.0).flex_wrap().items_center();
        for (index, attachment) in quick.attachments.iter().enumerate() {
            let kind = ansa_ai::attachments::classify(&attachment.name, &attachment.mime)
                .map(|kind| kind.as_str())
                .unwrap_or("file");
            pills = pills.child(
                row()
                    .key(format!("ai-attachment-{index}"))
                    .h(28.0)
                    .px(8.0)
                    .gap(6.0)
                    .items_center()
                    .radius(CHIP_RADIUS)
                    .fill(t.surface_raised)
                    .border(1.0, t.border)
                    .child(centered_icon(
                        match kind {
                            "image" => Icon::Image,
                            "pdf" => Icon::Doc,
                            _ => Icon::Documents,
                        },
                        28.0,
                        12.0,
                        t.muted_text,
                        scale,
                    ))
                    .child(
                        text(compact_attach_metadata(
                            &attachment.name,
                            kind,
                            attachment.bytes.len(),
                        ))
                        .font(mono(10.0, 500.0))
                        .color(t.text)
                        .max_w(220.0)
                        .truncate(),
                    )
                    .child(
                        row()
                            .key(format!("ai-attachment-remove-{index}"))
                            .role("button")
                            .label(format!("Remove {}", attachment.name))
                            .focusable(true)
                            .hit()
                            .size(18.0, 18.0)
                            .center()
                            .radius(5.0)
                            .hover(t.hover)
                            .cursor(Cursor::Pointer)
                            .on_press(move |s: &mut Launcher, _tx: &mut rune::Tx| {
                                if index < s.ai.quick.attachments.len() {
                                    s.ai.quick.attachments.remove(index);
                                }
                            })
                            .child(centered_icon(Icon::Close, 18.0, 12.0, t.muted_text, scale)),
                    ),
            );
        }
        if quick.attachments.len() > 1 {
            pills = pills.child(button(
                "ai-remove-attachments",
                "Remove all",
                false,
                t,
                |s, _tx| {
                    s.ai.quick.attachments.clear();
                },
            ));
        }
        pane = pane.child(pills);
    }

    if s.ai.config.suggested_replies && !quick.suggestions.is_empty() && !quick.stream.streaming {
        let mut row_suggestions = row().w_full().gap(6.0).flex_wrap().items_center();
        row_suggestions =
            row_suggestions.child(text("Suggested").font(mono(9.5, 500.0)).color(t.faint));
        for (index, suggestion) in quick.suggestions.iter().enumerate() {
            let label = suggestion.clone();
            row_suggestions = row_suggestions.child(
                row()
                    .key(format!("ai-suggestion-{index}"))
                    .role("button")
                    .label(suggestion.clone())
                    .focusable(true)
                    .hit()
                    .h(26.0)
                    .px(9.0)
                    .center()
                    .radius(CHIP_RADIUS)
                    .fill(if quick.suggestion_index == index {
                        t.selected(s.glass)
                    } else {
                        t.tile
                    })
                    .border(1.0, t.border)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut Launcher, tx: &mut rune::Tx| {
                        ai::quick_use_suggestion(s, index, tx);
                    })
                    .child(text(label).font(sans(11.0, 500.0)).color(t.text)),
            );
        }
        pane = pane.child(row_suggestions);
    }

    pane = pane.child(
        row()
            .w_full()
            .gap(6.0)
            .items_center()
            .child(keycap(platform_ui::enter_key(), t))
            .child(text("send").font(mono(10.0, 450.0)).color(t.faint))
            .child(keycap("Tab", t))
            .child(text("send").font(mono(10.0, 450.0)).color(t.faint))
            .child(keycap(&platform_ui::shortcut_label("Ctrl K"), t))
            .child(text("actions").font(mono(10.0, 450.0)).color(t.faint))
            .child(keycap(&platform_ui::shortcut_label("Ctrl P"), t))
            .child(text("model").font(mono(10.0, 450.0)).color(t.faint))
            .child(spacer())
            .child(
                text(if quick.stream.streaming {
                    "Streaming…"
                } else {
                    "Ready"
                })
                .font(mono(10.0, 500.0))
                .color(t.muted_text),
            ),
    );
    pane
}

/// Overlay menu for Quick AI (actions, model switch, reasoning, +).
pub(crate) fn quick_menu_overlay(s: &Launcher, t: &Theme) -> El {
    let rows = ai::quick_menu_rows(s);
    let title = match s.ai.quick.menu {
        Some(QuickMenu::Actions) => "Quick AI actions",
        Some(QuickMenu::Model) => "Switch model",
        Some(QuickMenu::Reasoning) => "Reasoning effort",
        Some(QuickMenu::Plus) => "Attach & search",
        None => "",
    };
    let mut list = col()
        .w_full()
        .gap(1.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .max_h(270.0);
    for (index, menu_row) in rows.into_iter().enumerate() {
        let selected = menu_row.selected;
        list = list.child(
            row()
                .key(format!("ai-menu-{index}"))
                .role("button")
                .label(menu_row.label.clone())
                .focusable(true)
                .hit()
                .w_full()
                .h(34.0)
                .px(10.0)
                .gap(8.0)
                .items_center()
                .radius(ROW_RADIUS)
                .fill(if selected { t.selected(s.glass) } else { CLEAR })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, tx: &mut rune::Tx| {
                    if s.ai.quick.menu.is_none() {
                        return;
                    }
                    s.ai.quick.menu_index = index;
                    ai::activate_quick_menu(s, tx);
                })
                .child(
                    text(menu_row.label)
                        .font(sans(12.0, 500.0))
                        .color(if menu_row.enabled {
                            t.text
                        } else {
                            t.muted_text
                        })
                        .grow(1.0)
                        .truncate(),
                )
                .child(
                    text(menu_row.hint)
                        .font(mono(9.5, 450.0))
                        .color(t.faint)
                        .truncate()
                        .max_w(140.0),
                ),
        );
    }
    col()
        .key("ai-menu")
        .pin(
            None,
            None,
            Some(FLOATING_FOOTER_INSET),
            Some(FLOATING_FOOTER_INSET + 42.0),
        )
        .w(360.0)
        .gap(0.0)
        .radius(CARD_RADIUS)
        .continuous_corners()
        .fill(t.modal_fill())
        .backdrop_blur(t.glass_blur(18.0))
        .border(1.0, t.border_strong)
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 12.0,
            blur: 36.0,
            spread: -6.0,
            color: Color::BLACK.alpha(0.36),
            inset: false,
        })
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(9.0)
                .gap(6.0)
                .items_center()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
                .border_layout()
                .child(icon(Icon::Layers.rune(), 13.0).color(t.muted_text))
                .child(text(title).font(sans(12.0, 600.0)).color(t.text))
                .child(spacer())
                .child(keycap("Esc", t)),
        )
        .child(col().w_full().padding(6.0).child(list))
}

// --- AI Chat window ----------------------------------------------------------

fn chat_sidebar_row(s: &Launcher, chat: &Chat, t: &Theme) -> El {
    let selected = s.ai.chat.selected.as_deref() == Some(chat.id.as_str());
    let id = chat.id.clone();
    let title = if chat.title.trim().is_empty() {
        "New chat"
    } else {
        chat.title.as_str()
    };
    let mut row_el = row()
        .key(format!("ai-chat-row-{}", chat.id))
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .hit()
        .w_full()
        .min_h(36.0)
        .px(9.0)
        .py(4.0)
        .gap(6.0)
        .items_center()
        .radius(ROW_RADIUS)
        .fill(if selected { t.selected(s.glass) } else { CLEAR })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, _tx: &mut rune::Tx| s.ai_open_chat(&id))
        .child(
            text(title.to_owned())
                .font(sans(12.0, if selected { 600.0 } else { 500.0 }))
                .color(t.text)
                .truncate()
                .grow(1.0),
        );
    if chat.pinned {
        row_el = row_el.child(icon(Icon::Pin.rune(), 11.0).color(t.muted_text));
    }
    row_el
}

fn chat_model_label(s: &Launcher, chat: Option<&Chat>) -> String {
    chat.and_then(|chat| s.ai_resolve_chat_model(chat))
        .map(|(provider, model, _)| format!("{} · {}", provider.name, model.label))
        .unwrap_or_else(|| "No model".to_owned())
}

pub(crate) fn ai_chat_view(s: &Launcher, cx: &mut Cx<Launcher>) -> El {
    let t = s.theme();
    cx.caption_color(t.text);
    let selected_chat = s.ai_chat_selected();
    let mut root = col()
        .key("ai-chat-root")
        .w_full()
        .h_full()
        .fill(if t.glass { CLEAR } else { t.background });

    let meter_label = selected_chat
        .map(|chat| chat.context_meter(&s.ai.config, 0).label())
        .unwrap_or_else(|| "0 tokens · $0.0000".to_owned());
    let mut header = row()
        .w_full()
        .h(52.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .border_layout()
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(el().size(8.0, 8.0).radius(2.0).fill(t.accent))
                .child(text("ansa ai").font(sans(13.0, 600.0)).color(t.text)),
        )
        .child(
            row()
                .key("ai-chat-model")
                .role("button")
                .label("Model")
                .focusable(true)
                .hit()
                .h(28.0)
                .px(9.0)
                .gap(5.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut rune::Tx| {
                    ai::ensure_quick_models(s);
                    s.ai.chat.menu = Some(QuickMenu::Model);
                    s.ai.chat.menu_index = 0;
                })
                .child(
                    text(chat_model_label(s, selected_chat))
                        .font(sans(11.0, 500.0))
                        .color(t.text)
                        .truncate()
                        .max_w(200.0),
                ),
        )
        .child(
            row()
                .key("ai-chat-actions")
                .role("button")
                .label("Chat actions")
                .focusable(true)
                .hit()
                .h(28.0)
                .px(9.0)
                .gap(5.0)
                .items_center()
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut rune::Tx| {
                    s.ai.chat.menu = if s.ai.chat.menu == Some(QuickMenu::Actions) {
                        None
                    } else {
                        Some(QuickMenu::Actions)
                    };
                    s.ai.chat.menu_index = 0;
                })
                .child(text("Actions").font(sans(11.0, 500.0)).color(t.text))
                .child(keycap(&platform_ui::shortcut_label("Ctrl K"), &t)),
        )
        .child(
            row()
                .key("ai-chat-new")
                .role("button")
                .label("New chat")
                .focusable(true)
                .hit()
                .h(28.0)
                .px(9.0)
                .center()
                .radius(CHIP_RADIUS)
                .fill(t.accent)
                .hover(t.accent_strong)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut rune::Tx| s.ai_new_chat_window())
                .child(text("New chat").font(sans(11.5, 600.0)).color(t.on_accent)),
        )
        .child(spacer())
        .child(
            text(meter_label)
                .font(mono(10.5, 450.0))
                .color(t.muted_text),
        );
    if selected_chat.is_some_and(|chat| chat.pinned) {
        header = header.child(icon(Icon::Pin.rune(), 13.0).color(t.muted_text));
    }
    root = root.child(header);

    let mut sidebar = col()
        .key("ai-chat-sidebar")
        .w(232.0)
        .h_full()
        .min_h(0.0)
        .py(10.0)
        .px(8.0)
        .gap(4.0)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .border_layout()
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    let groups = group_by_day(&s.ai.chat.chats, ansa_ai::store::now_ms());
    if groups.is_empty() {
        sidebar = sidebar.child(
            text("No conversations yet")
                .font(sans(11.5, 500.0))
                .color(t.muted_text)
                .px(8.0)
                .py(8.0),
        );
    }
    for group in groups {
        sidebar = sidebar.child(
            text(group.label)
                .font(mono(9.5, 600.0))
                .color(t.faint)
                .px(8.0)
                .pt(8.0)
                .pb(2.0),
        );
        for chat in group.chats {
            sidebar = sidebar.child(chat_sidebar_row(s, &chat, &t));
        }
    }

    let mut conversation = col()
        .key("ai-chat-conversation")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .gap(8.0)
        .padding(14.0);

    if let Some(menu) = s.ai.chat.menu {
        match menu {
            QuickMenu::Actions => {
                let mut menu_col = col()
                    .w_full()
                    .padding(6.0)
                    .gap(1.0)
                    .radius(CARD_RADIUS)
                    .fill(t.modal_fill())
                    .backdrop_blur(t.glass_blur(16.0))
                    .border(1.0, t.border_strong);
                let entries = [
                    "Pin / Unpin chat",
                    "Rename…",
                    "Copy transcript",
                    "Export Markdown",
                    "Delete chat",
                ];
                for (index, label) in entries.iter().enumerate() {
                    let selected = s.ai.chat.menu_index == index;
                    menu_col = menu_col.child(
                        row()
                            .key(format!("ai-chat-menu-{index}"))
                            .role("button")
                            .label(*label)
                            .focusable(true)
                            .hit()
                            .w_full()
                            .h(32.0)
                            .px(9.0)
                            .items_center()
                            .radius(ROW_RADIUS)
                            .fill(if selected { t.selected(s.glass) } else { CLEAR })
                            .hover(t.hover)
                            .cursor(Cursor::Pointer)
                            .on_press(move |s: &mut Launcher, tx: &mut rune::Tx| {
                                s.ai.chat.menu = None;
                                match index {
                                    0 => s.ai_toggle_pin(),
                                    1 => {
                                        s.ai_begin_rename();
                                        tx.focus("ai-rename", false);
                                    }
                                    2 => s.ai_copy_selected_chat(),
                                    3 => s.ai_export_selected_chat(),
                                    4 => s.ai_delete_selected_chat(),
                                    _ => {}
                                }
                            })
                            .child(text(*label).font(sans(12.0, 500.0)).color(t.text)),
                    );
                }
                conversation = conversation.child(menu_col);
            }
            QuickMenu::Model => {
                let mut menu_col = col()
                    .w_full()
                    .padding(6.0)
                    .gap(1.0)
                    .radius(CARD_RADIUS)
                    .fill(t.modal_fill())
                    .backdrop_blur(t.glass_blur(16.0))
                    .border(1.0, t.border_strong)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .max_h(190.0);
                let labels = s.ai_quick_model_labels();
                for (index, (reference, label)) in
                    s.ai.quick.models.iter().cloned().zip(labels).enumerate()
                {
                    let current =
                        selected_chat.and_then(|chat| chat.model.as_ref()) == Some(&reference);
                    let reference_clone = reference.clone();
                    menu_col = menu_col.child(
                        row()
                            .key(format!("ai-chat-model-{index}"))
                            .role("button")
                            .label(label.clone())
                            .focusable(true)
                            .hit()
                            .w_full()
                            .h(32.0)
                            .px(9.0)
                            .items_center()
                            .radius(ROW_RADIUS)
                            .fill(if current { t.selected(s.glass) } else { CLEAR })
                            .hover(t.hover)
                            .cursor(Cursor::Pointer)
                            .on_press(move |s: &mut Launcher, _tx: &mut rune::Tx| {
                                if let Some(chat) = s.ai_chat_selected_mut() {
                                    chat.model = Some(reference_clone.clone());
                                }
                                s.ai_save_selected_chat();
                                s.ai.chat.menu = None;
                            })
                            .child(text(label).font(sans(12.0, 500.0)).color(t.text)),
                    );
                }
                conversation = conversation.child(menu_col);
            }
            _ => {}
        }
    }

    if let Some(edit) = s.ai.chat.rename.as_ref() {
        conversation = conversation.child(
            text_input(edit, sans(13.0, 500.0))
                .key("ai-rename")
                .label("Chat name")
                .single_line()
                .grow(1.0)
                .h(34.0)
                .px(10.0)
                .radius(CONTROL_RADIUS)
                .fill(t.field)
                .border(1.0, t.border_strong)
                .color(t.text)
                .placeholder(
                    format!(
                        "Chat name — {} to save, Esc to cancel",
                        platform_ui::enter_key()
                    ),
                    t.muted_text,
                )
                .on_edit(|s: &mut Launcher| s.ai.chat.rename.as_mut().expect("rename input"))
                .on_input_change(|_s: &mut Launcher, _tx: &mut rune::Tx| {}),
        );
    }

    let mut messages = col()
        .key("ai-chat-messages")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .scroll(ScrollSpec { stick_bottom: true });
    match selected_chat {
        None => {
            messages = messages.child(
                col()
                    .w_full()
                    .grow(1.0)
                    .center()
                    .gap(8.0)
                    .child(text("Start a new conversation").font(sans(18.0, 600.0)).color(t.text))
                    .child(
                        text("Your chats are saved sealed in the local vault. Retention applies unless pinned.")
                            .font(sans(12.0, 450.0))
                            .color(t.muted_text)
                            .wrap(),
                    ),
            );
        }
        Some(chat) => {
            if chat.messages.is_empty() {
                messages = messages.child(
                    col()
                        .w_full()
                        .py(20.0)
                        .center()
                        .gap(6.0)
                        .child(
                            text("Send a message to begin")
                                .font(sans(14.0, 600.0))
                                .color(t.text),
                        )
                        .child(
                            text(format!(
                                "{} sends · {} for newline",
                                platform_ui::enter_key(),
                                platform_ui::shortcut_label("Shift+Enter")
                            ))
                            .font(mono(10.5, 450.0))
                            .color(t.faint),
                        ),
                );
            }
            let count = chat.messages.len();
            for (index, message) in chat.messages.iter().enumerate() {
                let is_last = index + 1 == count;
                let streaming_here = s.ai.chat.stream.streaming && is_last;
                messages = messages.child(message_block(message, &t, streaming_here, is_last));
            }
            if let Some(trace) = &s.ai.chat.stream.search_trace {
                messages = messages.child(
                    text(format!(
                        "Web search trace: “{}” · {} result(s)",
                        trace.query,
                        trace.results.len()
                    ))
                    .font(mono(10.0, 500.0))
                    .color(t.muted_text),
                );
            }
            if let Some(status) =
                s.ai.chat
                    .stream
                    .status
                    .as_ref()
                    .filter(|_| s.ai.chat.stream.streaming)
            {
                messages = messages.child(
                    text(status.clone())
                        .font(sans(11.0, 500.0))
                        .color(t.muted_text),
                );
            }
        }
    }
    conversation = conversation.child(messages);

    if let Some(error) = &s.ai.chat.error {
        conversation = conversation.child(
            text(format!("Error: {error}"))
                .font(sans(11.5, 500.0))
                .color(t.danger)
                .wrap(),
        );
    }
    if let Some(notice) = &s.ai.chat.notice {
        conversation = conversation.child(
            text(notice.clone())
                .font(mono(10.5, 500.0))
                .color(t.muted_text)
                .wrap(),
        );
    }

    if s.ai.config.suggested_replies
        && !s.ai.chat.suggestions.is_empty()
        && !s.ai.chat.stream.streaming
    {
        let mut suggestions = row().w_full().gap(6.0).flex_wrap().items_center();
        for (index, suggestion) in s.ai.chat.suggestions.iter().enumerate() {
            let value = suggestion.clone();
            suggestions = suggestions.child(
                row()
                    .key(format!("ai-chat-suggestion-{index}"))
                    .role("button")
                    .label(suggestion.clone())
                    .focusable(true)
                    .hit()
                    .h(26.0)
                    .px(9.0)
                    .center()
                    .radius(CHIP_RADIUS)
                    .fill(t.tile)
                    .border(1.0, t.border)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut Launcher, _tx: &mut rune::Tx| {
                        s.ai.chat.draft = rune::TextEdit::new(value.clone());
                        s.ai_send_chat();
                    })
                    .child(
                        text(suggestion.clone())
                            .font(sans(11.0, 500.0))
                            .color(t.text),
                    ),
            );
        }
        conversation = conversation.child(suggestions);
    }

    let draft_focused = s.ai.chat.draft.focused;
    let composer = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(
            text_input(&s.ai.chat.draft, sans(13.5, 450.0).lh(20.0))
                .key("ai-chat-draft")
                .label("Message AI")
                .grow(1.0)
                .h(42.0)
                .px(12.0)
                .radius(CONTROL_RADIUS)
                .fill(t.field)
                .border(
                    1.0,
                    if draft_focused {
                        t.border_strong
                    } else {
                        t.border
                    },
                )
                .color(t.text)
                .placeholder(
                    format!("Message AI… ({} sends)", platform_ui::enter_key()),
                    t.muted_text,
                )
                .on_edit(|s: &mut Launcher| &mut s.ai.chat.draft)
                .on_input_change(|s: &mut Launcher, _tx: &mut rune::Tx| {
                    s.ai.chat.draft.focused = true;
                }),
        )
        .child(if s.ai.chat.stream.streaming {
            button("ai-chat-stop", "Stop", true, &t, |s, _tx| {
                s.ai.chat.stream.cancel();
                s.ai.chat.notice = Some("Stopped".to_owned());
            })
        } else {
            button("ai-chat-send", "Send", true, &t, |s, _tx| s.ai_send_chat())
        });
    conversation = conversation.child(composer);
    let trust_label = match s.ai.config.mcp_trust {
        McpTrust::AskEachChat => "Ask Each Chat",
        McpTrust::AlwaysAllow => "Always Allow",
        McpTrust::NeverAllow => "Never Allow",
    };
    let translate_label = match s.ai.config.quick_actions.translate_engine {
        TranslateEngine::Model => "model",
        TranslateEngine::LocalOllama => "local",
    };
    conversation = conversation.child(
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(
                text(format!(
                    "MCP trust: {trust_label} · {} · {} · translate: {translate_label}",
                    if s.ai.config.web_search {
                        "web search on"
                    } else {
                        "web search off"
                    },
                    s.ai.config.retention.label()
                ))
                .font(mono(9.5, 450.0))
                .color(t.faint),
            )
            .child(spacer())
            .child(
                text(format!(
                    "Quick Actions: {}",
                    if s.ai.config.quick_actions.enabled {
                        "on"
                    } else {
                        "off"
                    }
                ))
                .font(mono(9.5, 450.0))
                .color(t.faint),
            ),
    );

    root = root.child(
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(sidebar)
            .child(conversation),
    );
    root
}

// --- Quick Action preview panel ---------------------------------------------

fn diff_el(panel: &QuickActionPanel, t: &Theme) -> El {
    let mut col_el = col().w_full().gap(2.0);
    if panel.diff.is_empty() {
        return col_el;
    }
    let mut line = row().w_full().flex_wrap().items_start().gap(0.0);
    for segment in &panel.diff {
        match segment {
            DiffSegment::Equal(value) => {
                line = line.child(
                    text(value.clone())
                        .font(sans(13.0, 450.0).lh(20.0))
                        .color(t.text),
                );
            }
            DiffSegment::Delete(value) => {
                line = line.child(
                    text(value.clone())
                        .font(sans(13.0, 450.0).lh(20.0))
                        .color(t.danger),
                );
            }
            DiffSegment::Insert(value) => {
                line = line.child(
                    text(value.clone())
                        .font(sans(13.0, 650.0).lh(20.0))
                        .color(Color::srgb(if t.dark { 0x51cf66 } else { 0x2b8a3e })),
                );
            }
        }
    }
    col_el = col_el.child(line);
    col_el
}

pub(crate) fn quick_action_view(s: &Launcher, cx: &mut Cx<Launcher>) -> El {
    let t = s.theme();
    cx.caption_color(t.text);
    let Some(state) = s.ai.qa_panel.as_ref() else {
        return col()
            .key("qa-empty")
            .w_full()
            .h_full()
            .center()
            .fill(if t.glass { CLEAR } else { t.background })
            .child(
                text("No Quick Action running")
                    .font(sans(13.0, 500.0))
                    .color(t.muted_text),
            );
    };
    let panel = &state.panel;
    let mut root = col()
        .key("qa-root")
        .w_full()
        .h_full()
        .fill(if t.glass { CLEAR } else { t.background })
        .padding(16.0)
        .gap(10.0);
    root = root.child(
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(el().size(8.0, 8.0).radius(2.0).fill(t.accent))
            .child(
                text(format!("Quick Action · {}", panel.action_name))
                    .font(sans(14.0, 650.0))
                    .color(t.text),
            )
            .child(spacer())
            .child(keycap("Esc", &t))
            .child(
                text(if panel.streaming {
                    "streaming…"
                } else {
                    "done"
                })
                .font(mono(10.0, 500.0))
                .color(t.muted_text),
            ),
    );
    if !panel.selection.trim().is_empty() {
        let excerpt: String = panel.selection.chars().take(180).collect();
        root = root.child(
            col()
                .w_full()
                .px(10.0)
                .py(7.0)
                .gap(2.0)
                .radius(CHIP_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(text("Selection").font(mono(9.5, 600.0)).color(t.faint))
                .child(
                    text(excerpt)
                        .font(sans(11.0, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        );
    }
    let mut body = col()
        .key("qa-result")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .padding(12.0)
        .gap(6.0)
        .radius(CARD_RADIUS)
        .fill(t.surface)
        .border(1.0, t.border);
    if panel.result.is_empty() && panel.streaming {
        body = body.child(
            row()
                .gap(6.0)
                .items_center()
                .child(el().size(6.0, 6.0).radius(3.0).fill(t.muted_text))
                .child(
                    text("Reading selection and generating…")
                        .font(sans(12.5, 500.0))
                        .color(t.muted_text),
                ),
        );
    } else if !panel.result.is_empty() {
        body = body.child(diff_el(panel, &t));
    }
    if let Some(error) = &panel.error {
        body = body.child(
            text(format!("Error: {error}"))
                .font(sans(12.0, 500.0))
                .color(t.danger)
                .wrap(),
        );
    }
    if let Some(notice) = &panel.notice {
        body = body.child(
            text(notice.clone())
                .font(mono(10.5, 500.0))
                .color(t.muted_text)
                .wrap(),
        );
    }
    root = root.child(body);
    let mut buttons = row().w_full().gap(8.0).items_center();
    buttons = buttons.child(
        text(if panel.streaming {
            "Esc cancels".to_owned()
        } else {
            format!("{} applies", platform_ui::enter_key())
        })
        .font(mono(10.0, 450.0))
        .color(t.faint)
        .grow(1.0),
    );
    buttons = buttons.child(button("qa-copy", "Copy", false, &t, |s, _tx| {
        s.ai_quick_action_copy();
    }));
    if panel.streaming {
        buttons = buttons.child(button("qa-cancel", "Cancel", false, &t, |s, _tx| {
            s.ai_cancel_quick_action();
        }));
    } else {
        buttons = buttons.child(button("qa-replace", "Replace", true, &t, |s, _tx| {
            s.ai_quick_action_replace();
        }));
        buttons = buttons.child(button("qa-close", "Close", false, &t, |s, tx| {
            s.ai_close_quick_action();
            tx.close_window();
        }));
    }
    root = root.child(buttons);
    root
}
