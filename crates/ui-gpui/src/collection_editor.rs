//! Purpose-built editors using the launcher's shared fields and action controls.

use crate::design::Tokens;
use crate::feature_mode::{FeatureForm, quote_arguments, split_arguments};
use crate::launcher_view::control;
use crate::visual::{Icon, Palette, icon};
use crate::*;
use gpui::{AnyElement, Div, FontWeight, Stateful, px};
use gpui_kit::component::Sizable as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::list::ListItem;

pub(crate) const TWO_COLUMNS_WIDTH: f32 = 650.;

pub(crate) fn render(
    launcher: &Launcher,
    window: &Window,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let Some(form) = launcher.local.form.as_ref() else {
        return div().into_any_element();
    };
    let tokens = Tokens::new(palette);
    let editor = Editor {
        launcher,
        form,
        window,
        palette,
        tokens,
    };
    let content = div()
        .id("collection-editor-screen")
        .key_context("CollectionEditor")
        .size_full()
        .flex()
        .flex_col()
        .relative()
        .child(
            div()
                .id("editor-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&launcher.editor_scroll)
                .px(px(24.))
                .py(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .children((0..form.field_count()).map(|index| editor.field(index, cx))),
                ),
        )
        .when_some(
            form.error.as_ref().filter(|_| form.error_field.is_none()),
            |el, error| {
                el.child(
                    div()
                        .absolute()
                        .bottom(px(10.))
                        .left(px(24.))
                        .right(px(24.))
                        .child(
                            Alert::error("collection-form-error", error.clone())
                                .xsmall()
                                .banner()
                                .rounded(px(10.))
                                .border_1()
                                .border_color(tokens.line)
                                .bg(tokens.surface)
                                .px(px(12.))
                                .py(px(8.))
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(tokens.danger),
                        ),
                )
            },
        )
        .when_some(form.placeholder, |el, selected| {
            el.child(
                div()
                    .id("dismiss-placeholder-picker")
                    .absolute()
                    .inset_0()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.toggle_placeholder_picker(window, cx)
                    })),
            )
            .child(picker(launcher, selected, palette, cx))
        });
    content.into_any_element()
}

struct Editor<'a> {
    launcher: &'a Launcher,
    form: &'a FeatureForm,
    window: &'a Window,
    palette: Palette,
    tokens: Tokens,
}

impl Editor<'_> {
    fn helper(&self, index: usize) -> &'static str {
        match (self.form.is_snippet(), index) {
            (true, 0) => "Use a name you'll recognize in search.",
            (true, 1) => "Type it in any app and ansa expands it.",
            (true, 2) => "Enter adds a tag. Ctrl+Backspace removes the last.",
            (true, 3) => "Placeholders fill in values such as the date or clipboard text.",
            (false, 0) => "Use a name you'll recognize in search.",
            (false, 1) => "A short alias for finding this entry in ansa.",
            (false, 2) => "Executable name or path. Ctrl+O opens the picker.",
            (false, 3) => "Quote values containing spaces. Arguments are passed directly.",
            (false, 4) => "Leave blank to inherit. Ctrl+O opens the picker.",
            (false, 5) => "Describe what this command does.",
            _ => "",
        }
    }

    fn field(&self, index: usize, cx: &mut Context<Launcher>) -> Stateful<Div> {
        let palette = self.palette;
        let tokens = self.tokens;
        let snippet = self.form.is_snippet();
        let body = snippet && index == 3;
        let tags = snippet && index == 2;
        let path = !snippet && matches!(index, 2 | 4);
        let keyword = index == 1;
        let monospace = keyword || body || (!snippet && matches!(index, 2..=4));
        let optional = if snippet {
            matches!(index, 1 | 2)
        } else {
            matches!(index, 1 | 3 | 4 | 5)
        };
        let error = self
            .form
            .error
            .as_ref()
            .filter(|_| self.form.error_field == Some(index));
        let input = &self.launcher.form_inputs[index];
        let focused = input.focus_handle(cx).is_focused(self.window)
            || (body && self.form.placeholder.is_some());
        let field_border = if error.is_some() {
            tokens.danger
        } else if focused {
            tokens.line_strong
        } else {
            tokens.line
        };
        let field_height = if body {
            160.
        } else {
            (20. * self.form.visible_lines(index) as f32 + 18.).max(38.)
        };
        let control_surface = div()
            .id(("editor-input", index))
            .when(path, |el| el.key_context("ScriptPath"))
            .when(tags, |el| el.key_context("SnippetTags"))
            .h(px(field_height))
            .w_full()
            .when(keyword, |el| el.max_w(px(220.)))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(12.))
            .border_1()
            .border_color(field_border)
            .bg(tokens.field)
            .when(!focused && error.is_none(), |el| {
                el.hover(|style| style.border_color(tokens.line_strong))
            })
            .px(px(12.))
            .when(body, |el| el.py(px(10.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(body, |el| el.h_full())
                    .when(monospace, |el| el.font_family(visual::MONO))
                    .child(input.clone()),
            )
            .when(path, |el| {
                let busy = self.form.choosing_path;
                el.child(div().h(px(18.)).w(px(1.)).bg(tokens.line)).child(
                    control(
                        if index == 2 {
                            "pick-program"
                        } else {
                            "pick-directory"
                        },
                        palette,
                        cx,
                    )
                    .h(px(26.))
                    .when_else(
                        busy,
                        |el| el.opacity(0.45).cursor_default(),
                        |el| {
                            el.on_click(cx.listener(move |this, _, window, cx| {
                                this.pick_script_path(index, window, cx)
                            }))
                        },
                    )
                    .child("Browse…"),
                )
            });

        let mut field = div()
            .id(("editor-field", index))
            .w_full()
            .flex()
            .items_start()
            .gap(px(24.))
            .py(px(12.))
            .border_b_1()
            .border_color(tokens.line)
            .child(
                div()
                    .w(px(160.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .pt(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tokens.ink)
                            .child(self.form.field_labels()[index])
                            .when(optional, |el| {
                                el.child(
                                    div()
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::NORMAL)
                                        .text_color(tokens.faint)
                                        .child("Optional"),
                                )
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .line_height(px(16.))
                            .text_color(tokens.faint)
                            .child(self.helper(index)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(control_surface)
                    .when(tags && !self.form.tags.is_empty(), |el| {
                        el.child(self.tag_chips(cx))
                    })
                    .when(body, |el| {
                        el.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(6.))
                                .pt(px(2.))
                                .children(ansa_snippets::PLACEHOLDER_NAMES.iter().enumerate().map(
                                    |(placeholder_index, name)| {
                                        let id = ("placeholder-chip", placeholder_index);
                                        control(id, palette, cx)
                                            .h(px(24.))
                                            .px(px(8.))
                                            .rounded(px(10.))
                                            .border_1()
                                            .border_color(tokens.line)
                                            .bg(tokens.bg.opacity(0.0))
                                            .font_family(visual::MONO)
                                            .text_size(px(11.5))
                                            .text_color(tokens.muted)
                                            .child(format!("{{{name}}}"))
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.insert_placeholder(
                                                    placeholder_index,
                                                    window,
                                                    cx,
                                                )
                                            }))
                                    },
                                ))
                                .child(
                                    control("choose-placeholder", palette, cx)
                                        .h(px(24.))
                                        .px(px(8.))
                                        .rounded(px(10.))
                                        .border_1()
                                        .border_color(tokens.line)
                                        .bg(tokens.surface)
                                        .text_size(px(11.5))
                                        .text_color(tokens.muted)
                                        .child("All placeholders…")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.toggle_placeholder_picker(window, cx)
                                        })),
                                ),
                        )
                    })
                    .when(error.is_some(), |el| {
                        el.child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(17.))
                                .text_color(tokens.danger)
                                .child(error.cloned().unwrap_or_default()),
                        )
                    })
                    .when(!snippet && index == 4, |el| {
                        el.child(command_preview(self.form, tokens))
                    }),
            );
        field = field.child(div());
        field
    }

    fn tag_chips(&self, cx: &mut Context<Launcher>) -> Stateful<Div> {
        let palette = self.palette;
        let tokens = self.tokens;
        div()
            .id("snippet-tag-chips")
            .max_h(px(100.))
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(self.form.tags.iter().enumerate().map(|(index, tag)| {
                control(("remove-snippet-tag", index), palette, cx)
                    .h(px(26.))
                    .px(px(8.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(tokens.line)
                    .bg(tokens.surface)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.remove_editor_tag(Some(index), window, cx)
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(tokens.ink)
                            .child(tag.clone())
                            .child(div().text_color(tokens.faint).child("×")),
                    )
            }))
    }
}

fn command_preview(form: &FeatureForm, tokens: Tokens) -> Div {
    let program = form.values[2].trim();
    let preview = if program.is_empty() {
        "Choose a program to preview the command.".to_owned()
    } else if let Ok(args) = split_arguments(&form.values[3]) {
        let argv: Vec<_> = std::iter::once(program.to_owned()).chain(args).collect();
        let preview = quote_arguments(&argv);
        let mut bounded: String = preview.chars().take(480).collect();
        if bounded.len() < preview.len() {
            bounded.push('…');
        }
        bounded
    } else {
        "Finish the quoted argument to preview the command.".to_owned()
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .pt(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tokens.faint)
                        .child("Command preview"),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(tokens.faint)
                        .child("Direct execution"),
                ),
        )
        .child(
            div()
                .id("command-preview")
                .min_h(px(36.))
                .max_h(px(76.))
                .overflow_y_scroll()
                .rounded(px(12.))
                .border_1()
                .border_color(tokens.line)
                .bg(tokens.bg)
                .px(px(12.))
                .py(px(8.))
                .font_family(visual::MONO)
                .text_size(px(12.))
                .line_height(px(19.))
                .text_color(if program.is_empty() {
                    tokens.muted
                } else {
                    tokens.ink
                })
                .child(preview),
        )
}

fn picker(
    launcher: &Launcher,
    selected: usize,
    palette: Palette,
    cx: &mut Context<Launcher>,
) -> AnyElement {
    let tokens = Tokens::new(palette);
    let descriptions = [
        "Current date",
        "Current time",
        "Current date and time",
        "Clipboard text",
        "Unique identifier",
    ];
    gpui::deferred(
        div()
            .id("placeholder-picker")
            .key_context("Launcher")
            .track_focus(&launcher.actions_focus)
            .absolute()
            .left(px(200.))
            .top(px(260.))
            .w(px(280.))
            .occlude()
            .border_1()
            .border_color(tokens.line_strong)
            .rounded(px(14.))
            .bg(tokens.surface)
            .shadow_lg()
            .p(px(4.))
            .child(
                div()
                    .px(px(8.))
                    .py(px(5.))
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(tokens.faint)
                    .child("Insert placeholder"),
            )
            .children(
                ansa_snippets::PLACEHOLDER_NAMES
                    .iter()
                    .zip(descriptions)
                    .enumerate()
                    .map(|(index, (name, description))| {
                        ListItem::new(("placeholder-option", index))
                            .selected(index == selected)
                            .h(px(32.))
                            .rounded(px(10.))
                            .px(px(8.))
                            .py(px(0.))
                            .gap(px(8.))
                            .cursor_pointer()
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .font_family(visual::MONO)
                                            .text_size(px(12.))
                                            .text_color(tokens.ink)
                                            .child(format!("{{{name}}}")),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(px(12.))
                                            .text_color(tokens.faint)
                                            .child(description),
                                    )
                                    .when(index == selected, |el| {
                                        el.child(icon(Icon::Right, 12., tokens.muted))
                                    }),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.insert_placeholder(index, window, cx)
                            }))
                    }),
            ),
    )
    .with_priority(11)
    .into_any_element()
}
