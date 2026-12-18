//! Search/result list rendering.
//!
//! Owns the result list itself, including section headings and per-row
//! hit-testing. Selection state lives in the engine; this view only renders it.

use crate::result_groups::ResultSlot;
use crate::visual::{MONO, ROW_HEIGHT, ROW_HEIGHT_METADATA, ScrollThumb, highlight, section};
use crate::*;
use gpui_kit::component::list::ListItem;

pub(crate) const LIST_INSET: f32 = 8.;
const ROW_PADDING: f32 = 12.;
const ROW_GAP: f32 = 12.;
const ARTWORK_SIZE: f32 = 28.;
const CATEGORY_WIDTH: f32 = 80.;
const ALIAS_WIDTH: f32 = 92.;

/// Description shown under a title, when it adds information.
///
/// Application and quicklink rows carry a provider description that only
/// restates the row's own kind and platform ("Packaged application · Windows").
/// Repeating it on every row costs a line and squeezes the title, so it is
/// dropped. Window-management commands keep their operation description, and
/// clipboard, snippet and script rows keep theirs.
fn row_description(command: &Command) -> Option<&str> {
    let subtitle = command.subtitle.as_deref()?.trim();
    if subtitle.is_empty() {
        return None;
    }
    match &command.kind {
        CommandKind::Application { .. } | CommandKind::Quicklink { .. } => None,
        _ => Some(subtitle),
    }
}

impl Launcher {
    /// A trailing category label is only worth a column when kinds are mixed.
    fn results_have_mixed_categories(&self) -> bool {
        let mut first = None;
        self.engine
            .results()
            .iter()
            .map(|command| result_presentation::command(command).category)
            .any(|category| match first {
                None => {
                    first = Some(category);
                    false
                }
                Some(known) => known != category,
            })
    }

    /// Metadata rows need more vertical room than single-line home rows.
    pub(crate) fn results_row_height(&self) -> f32 {
        if self
            .engine
            .results()
            .iter()
            .any(|command| row_description(command).is_some())
        {
            ROW_HEIGHT_METADATA
        } else {
            ROW_HEIGHT
        }
    }

    /// Top padding of the results list.
    ///
    /// A leading section heading already carries its own vertical rhythm, so the
    /// list must not add a second gap above it.
    pub(crate) fn list_top_inset(&self) -> f32 {
        match self.result_slots().first() {
            Some(ResultSlot::Heading(_)) => 0.,
            _ => LIST_INSET,
        }
    }

    pub(crate) fn render_results(&self, palette: Palette, cx: &Context<Self>) -> impl IntoElement {
        let count = self.engine.results().len();
        let has_query = !self.engine.query().trim().is_empty();
        let show_category = self.results_have_mixed_categories();
        let slots_now = self.result_slots();
        // Grouped results already carry a section heading, so the "Search Results"
        // strip would only repeat a label and add a second heading's worth of
        // space. The count then rides on the first heading instead.
        let strip = has_query && !matches!(slots_now.first(), Some(ResultSlot::Heading(_)));
        let list = uniform_list(
            "results",
            slots_now.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                let slots = this.result_slots();
                let row_height = this.results_row_height();
                let total = this.engine.results().len();
                range
                    .map(|slot| match slots.get(slot) {
                        Some(ResultSlot::Heading(label)) => {
                            let label = *label;
                            let heading = section(label, palette).w_full();
                            // The first heading carries the result count when the
                            // strip is omitted, so nothing is lost.
                            let heading = if has_query && slot == 0 {
                                heading.child(format!(
                                    "{total} {}",
                                    if total == 1 { "result" } else { "results" }
                                ))
                            } else {
                                heading
                            };
                            div()
                                .h(px(row_height))
                                .w_full()
                                .flex()
                                .items_center()
                                .child(heading)
                                .into_any_element()
                        }
                        Some(ResultSlot::Row(index)) => this
                            .result_row(*index, row_height, show_category, palette, window, cx)
                            .into_any_element(),
                        None => div().into_any_element(),
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .size_full();
        let list = if self.results_scrollbar_visible {
            list.with_decoration(ScrollThumb(palette.scrollbar))
        } else {
            list
        };
        let list = list.on_scroll(cx.listener(|this, _event: &gpui::ScrollEvent, _, cx| {
            this.pulse_results_scrollbar(cx);
        }));
        #[cfg(feature = "upstream-candidate")]
        let list = list.track_scroll(&self.scroll);
        #[cfg(not(feature = "upstream-candidate"))]
        let list = list.track_scroll(self.scroll.clone());

        let results = div()
            .id("results-list")
            .size_full()
            .flex()
            .flex_col()
            .px(px(LIST_INSET))
            .pt(px(self.list_top_inset()))
            .pb(px(LIST_INSET));
        #[cfg(feature = "upstream-candidate")]
        let results = results
            .role(Role::List)
            .aria_label(if has_query {
                "Search results"
            } else {
                "Launcher home"
            })
            .aria_size_of_set(count);
        results
            .when(strip, |el| {
                // Flat result lists have no section heading, so the strip is the
                // only label. It uses a row-height band so it is not squeezed
                // under the header rule.
                let strip_height = self.results_row_height();
                el.child(
                    div()
                        .h(px(strip_height))
                        .w_full()
                        .flex()
                        .items_center()
                        .child(
                            // The wrapper is a row, so the strip has to claim the
                            // full width for the count to sit at the right edge.
                            section("Search Results", palette).w_full().child(format!(
                                "{count} {}",
                                if count == 1 { "result" } else { "results" }
                            )),
                        ),
                )
            })
            .child(div().flex_1().min_h_0().child(list))
    }

    fn result_row(
        &self,
        index: usize,
        row_height: f32,
        show_category: bool,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = palette.theme;
        let command = &self.engine.results()[index];
        let selected = self.engine.selected_index() == Some(index);
        let command_id = command.id.clone();
        let hover_id = command_id.clone();
        let token = self.engine.query_token();
        let pinned = self.engine.signals().is_favorite(&command.id);
        let presentation = result_presentation::command(command);
        let artwork = self.result_artwork(command, ARTWORK_SIZE, palette, window, cx);
        let description = row_description(command).map(str::to_owned);
        // GPUI 0.2 measures nowrap text before the flex column's width
        // resolves. Give both lines a definite width for ellipsis measurement.
        let reserved = 2.
            + 2. * (LIST_INSET + ROW_PADDING + ROW_GAP)
            + ARTWORK_SIZE
            + if show_category { CATEGORY_WIDTH } else { 0. }
            + if command.alias.is_some() {
                ALIAS_WIDTH + 8.
            } else {
                0.
            }
            + if pinned { 14. + 8. } else { 0. };
        let text_width = (crate::visual::panel_width(window) - px(reserved)).max(px(0.));
        let title = command.title.clone();
        #[cfg(feature = "upstream-candidate")]
        let label = match description.as_deref() {
            Some(description) => format!("{title}. {description}"),
            None => title.clone(),
        };
        let row = ListItem::new(SharedString::from(format!("result-body:{command_id}")))
            .selected(selected)
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.panel.is_none()
                    && !this.is_composing(cx)
                    && this.engine.query_token() == token
                    && this.engine.selected_index() != Some(index)
                    && this
                        .engine
                        .results()
                        .get(index)
                        .is_some_and(|row| row.id == hover_id)
                    && this.engine.select_index(index)
                {
                    #[cfg(feature = "upstream-candidate")]
                    {
                        this.selection_announcement = None;
                    }
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _event, window, cx| {
                if this.panel.is_some()
                    || this.is_composing(cx)
                    || this.engine.query_token() != token
                {
                    return;
                }
                if let Some(current) = this
                    .engine
                    .results()
                    .iter()
                    .position(|command| command.id == command_id)
                {
                    this.engine.select_index(current);
                    #[cfg(feature = "upstream-candidate")]
                    if matches!(_event, gpui::ClickEvent::Keyboard(_)) {
                        // UIA SelectionItem.Select is delivered as a keyboard click.
                        this.announce_selection();
                        compat::focus(window, &this.input.focus_handle(cx), cx);
                        cx.notify();
                        return;
                    }
                    this.execute_primary(window, cx);
                }
            }))
            .size_full()
            .line_height(px(18.))
            .py(px(0.))
            .px(px(ROW_PADDING))
            .rounded(px(8.))
            .cursor_pointer()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(ROW_GAP))
                    .child(artwork)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(
                                div()
                                    .w(text_width)
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(14.))
                                    .line_height(px(18.))
                                    .child(highlight(
                                        title,
                                        self.engine.query(),
                                        palette.accent_text,
                                    )),
                            )
                            .when_some(description, |el, description| {
                                el.child(
                                    div()
                                        .mt(px(1.))
                                        .w(text_width)
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .text_color(palette.subtle.opacity(0.85))
                                        .child(description),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            .text_size(px(12.))
                            .text_color(palette.subtle)
                            .when(pinned, |el| el.child(icon(Icon::Pin, 14., theme.accent)))
                            .when_some(command.alias.clone(), |el, alias| {
                                el.child(
                                    crate::visual::chip(alias, palette)
                                        .max_w(px(ALIAS_WIDTH))
                                        .font_family(MONO)
                                        .line_height(px(20.)),
                                )
                            })
                            .when(show_category, |el| {
                                el.child(
                                    div()
                                        .w(px(CATEGORY_WIDTH))
                                        .text_right()
                                        .child(presentation.category),
                                )
                            }),
                    ),
            );
        #[cfg(feature = "upstream-candidate")]
        let row = row
            .accessibility_label(label)
            .role(Role::ListItem)
            .aria_selected(selected)
            .aria_position_in_set(index);
        div()
            .id(SharedString::from(format!("result-row:{}", command.id)))
            .relative()
            .h(px(row_height))
            .w_full()
            .child(row)
    }
}
