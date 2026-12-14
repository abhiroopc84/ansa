//! Root search's zero-query projection. Catalogs and execution remain owned by
//! the regular providers and dispatch path.
use crate::launcher_view::with_tooltip;
use crate::*;
use ansa_core::{MAX_USAGE_SIGNAL, SearchSignals};
use ansa_storage::{
    LauncherHistory, LauncherPreferences, LauncherUse, RootReset, SettingKey, SettingValue,
    WindowMode,
};
use gpui_kit::component::label::Label;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) const WIDTH: f32 = 780.;
pub(crate) const EXPANDED_HEIGHT: f32 = 552.;
pub(crate) const HEADER_HEIGHT: f32 = 62.;
pub(crate) const FOOTER_HEIGHT: f32 = 42.;
/// Shortest expanded Home frame: header, footer, one section heading and three
/// rows.
pub(crate) const HOME_MIN_HEIGHT: f32 = HEADER_HEIGHT
    + FOOTER_HEIGHT
    + 2. * crate::views::results::LIST_INSET
    + 3. * crate::visual::ROW_HEIGHT;

/// Frame height for the zero-query Home: content height, widened only as far as
/// an open overlay needs, and never beyond the standard expanded class.
///
/// Opening the Action Panel supplies an expansion *reason* but not a bigger
/// window: over Home the overlay has to fit, and that is all.
pub(crate) fn overlay_height(content: f32, overlay: f32) -> f32 {
    content.max(overlay).clamp(HOME_MIN_HEIGHT, EXPANDED_HEIGHT)
}
const STRIP_HEIGHT: f32 = 44.;
const STRIP_CAPACITY: usize = 8;
const USAGE_CAPACITY: usize = 512;
const ALIAS_PROVIDER: &str = "launcher-aliases";
pub(crate) const SETTINGS_TITLE: &str = "Integration status";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presentation {
    SearchOnly,
    FavoritesStrip,
    Expanded,
}

impl Presentation {
    fn derive(
        mode: WindowMode,
        query: bool,
        child: bool,
        overlay: bool,
        manual: Option<bool>,
        strip: bool,
    ) -> Self {
        if query || child || overlay || manual.unwrap_or(mode == WindowMode::Expanded) {
            Self::Expanded
        } else if strip {
            Self::FavoritesStrip
        } else {
            Self::SearchOnly
        }
    }

    pub(crate) const fn height(self) -> f32 {
        match self {
            Self::SearchOnly => HEADER_HEIGHT + 2.,
            Self::FavoritesStrip => HEADER_HEIGHT + STRIP_HEIGHT + 2.,
            Self::Expanded => EXPANDED_HEIGHT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Section {
    Runs,
    Favorites,
    Suggestions,
    Commands,
}

impl Section {
    fn label(self) -> &'static str {
        match self {
            Self::Runs => "Active Runs",
            Self::Favorites => "Favorites",
            Self::Suggestions => "Suggestions",
            Self::Commands => "Commands",
        }
    }
}

#[derive(Default)]
struct HomeModel {
    rows: Vec<Command>,
    // Index into selectable rows, independent of the list's visual slots.
    headings: Vec<(usize, Section)>,
    favorites: Vec<Command>,
}

impl HomeModel {
    fn section(&mut self, section: Section, items: Vec<Command>) {
        if !items.is_empty() {
            self.headings.push((self.rows.len(), section));
            self.rows.extend(items);
        }
    }
}

/// Compact, truthful facts shown at the end of the settings page.
pub(crate) struct SettingsSummary {
    pub(crate) applications: String,
    pub(crate) summon: String,
    pub(crate) appearance: String,
    pub(crate) vault: String,
    pub(crate) storage: String,
}

fn settings_group_label(label: &'static str, palette: Palette) -> Label {
    Label::new(label.to_uppercase())
        .id(SharedString::from(format!("settings-group:{label}")))
        .h(px(22.))
        .px(px(8.))
        .flex()
        .items_center()
        .text_size(px(10.5))
        .line_height(px(14.))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(palette.subtle)
}

/// Small window sketch that shows what each window mode actually looks like.
fn mode_preview(mode: WindowMode, palette: Palette) -> gpui::Div {
    div()
        .w(px(46.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(4.))
        .rounded(px(5.))
        .bg(palette.key)
        .child(div().h(px(6.)).rounded(px(2.)).bg(palette.subtle))
        .when(mode == WindowMode::Expanded, |el| {
            el.child(div().h(px(4.)).rounded(px(2.)).bg(palette.line))
                .child(div().h(px(4.)).rounded(px(2.)).bg(palette.line))
                .child(div().h(px(4.)).rounded(px(2.)).bg(palette.line))
        })
}

#[derive(Default)]
pub(crate) struct Home {
    pub(crate) preferences: LauncherPreferences,
    history: LauncherHistory,
    history_revision: Option<u64>,
    preference_revision: Option<u64>,
    model: HomeModel,
    // Refresh only when a catalog, preferences, activity, or the recency clock changed.
    model_key: Option<(u64, u64, Option<CommandId>)>,
    alias_catalog_revision: Option<u64>,
    pub(crate) alias_target: Option<CommandId>,
    pub(crate) editing_hotkey: bool,
    pub(crate) manual: Option<bool>,
    pub(crate) strip_focus: Option<usize>,
    pub(crate) settings_focus: usize,
    settings_scroll: gpui::ScrollHandle,
    hidden_at: Option<Instant>,
    requested_height: Option<(f32, f32)>,
}

#[cfg(windows)]
fn refresh_windows_frames(window: &mut Window, remaining: u8) {
    if remaining == 0 {
        return;
    }
    window.refresh();
    window.on_next_frame(move |window, _| refresh_windows_frames(window, remaining - 1));
}

pub(crate) fn favoriteable(command: &Command) -> bool {
    !matches!(command.search_role, ansa_domain::SearchRole::OpenWindow)
        && (matches!(
            command.kind,
            CommandKind::Application { .. }
                | CommandKind::Quicklink { .. }
                | CommandKind::Builtin(_)
        ) || matches!(command.id.namespace(), "snippet" | "script" | "window")
            || command.id.as_str() == ansa_alpha::CLIPBOARD_MANAGE_COMMAND_ID)
}

fn current_hour() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 3600
}

fn suggestion_score(usage: LauncherUse, hour: u64) -> u64 {
    // Two-week linear decay of a capped, sublinear frequency signal.
    let freshness = 336_u64.saturating_sub(hour.saturating_sub(usage.last_used_hour));
    (100 * u64::from(usage.count.min(MAX_USAGE_SIGNAL))).isqrt() * freshness
}

fn safe_home_row(command: &Command) -> Command {
    let mut row = command.clone();
    // A title is enough here; feature subtitles can contain paths or text previews.
    row.subtitle = None;
    row
}

fn assemble_home<'a>(
    commands: impl Iterator<Item = &'a Command>,
    preferences: &LauncherPreferences,
    history: &LauncherHistory,
    run: Option<Command>,
    hour: u64,
    running_script: Option<&str>,
) -> HomeModel {
    let mut available = HashMap::new();
    for command in commands.filter(|command| favoriteable(command)) {
        available.entry(command.id.as_str()).or_insert(command);
    }
    let mut model = HomeModel::default();
    if preferences.show_active_runs {
        model.section(Section::Runs, run.into_iter().collect());
    }
    let mut used = HashSet::new();
    model.favorites = history
        .favorites
        .iter()
        .filter_map(|id| {
            let command = available.get(id.as_str())?;
            used.insert(command.id.as_str())
                .then(|| safe_home_row(command))
        })
        .collect();
    if preferences.show_favorites {
        let favorites = model.favorites.clone();
        model.section(Section::Favorites, favorites);
    }
    if preferences.learn_usage && preferences.show_suggestions {
        let mut candidates: Vec<_> = history
            .usage
            .iter()
            .filter_map(|(id, usage)| {
                let command = available.get(id.as_str())?;
                // The live run already owns the single runner slot; offering
                // its definition again cannot execute anything.
                if command.id.namespace() == "script" && running_script == Some(command.id.local())
                {
                    return None;
                }
                let score = suggestion_score(*usage, hour);
                (score > 0 && !used.contains(command.id.as_str())).then_some((
                    Reverse(score),
                    command.id.as_str(),
                    *command,
                ))
            })
            .collect();
        candidates.sort_unstable_by_key(|(score, id, _)| (*score, *id));
        model.section(
            Section::Suggestions,
            candidates
                .into_iter()
                .take(5)
                .map(|(_, id, command)| {
                    used.insert(id);
                    safe_home_row(command)
                })
                .collect(),
        );
    }
    if preferences.show_commands {
        model.section(
            Section::Commands,
            [
                ansa_alpha::CLIPBOARD_MANAGE_COMMAND_ID,
                ansa_alpha::SNIPPET_MANAGE_COMMAND_ID,
                ansa_alpha::SCRIPT_MANAGE_COMMAND_ID,
                ansa_alpha::WINDOW_CATALOG_COMMAND_ID,
                "ansa:settings",
                "builtin:settings",
                ansa_alpha::WINDOW_MANAGE_COMMAND_ID,
                "ansa:about",
                "builtin:about",
            ]
            .into_iter()
            .filter_map(|id| {
                let command = available.get(id)?;
                used.insert(id).then(|| safe_home_row(command))
            })
            .take(6)
            .collect(),
        );
    }
    model
}

impl Launcher {
    #[cfg(windows)]
    pub(crate) fn place_windows_launcher(&self) {
        if let Some(hwnd) = self.native_handle
            && let Err(error) = ansa_platform_windows::place_launcher(
                hwnd,
                WIDTH,
                self.launcher_height(),
                EXPANDED_HEIGHT,
            )
        {
            eprintln!("Launcher placement: {error}");
        }
    }

    pub(crate) fn can_favorite(&self, command: &Command) -> bool {
        favoriteable(command)
            && !self
                .native_entries
                .iter()
                .any(|app| app.broken.is_some() && app.id == command.id.as_str())
    }

    pub(crate) fn presentation(&self) -> Presentation {
        #[cfg(windows)]
        let window_editor = self.local.window_config.editor.is_some();
        #[cfg(not(windows))]
        let window_editor = false;
        Presentation::derive(
            self.home.preferences.window_mode,
            !self.engine.query().trim().is_empty(),
            self.local.mode.is_some()
                || self.detail.is_some()
                || self.setup.is_some()
                || self.form_open()
                || window_editor,
            self.panel.is_some() || self.home.alias_target.is_some(),
            self.home.manual,
            self.home.preferences.compact_favorites
                && self.home.preferences.show_favorites
                && !self.home.model.favorites.is_empty(),
        )
    }

    /// Height for the current presentation.
    ///
    /// Zero-query Home sizes to its own content between [`HOME_MIN_HEIGHT`] and
    /// [`EXPANDED_HEIGHT`], so an established Home does not sit above a large
    /// unused region. Every other state keeps a stable size class: the frame
    /// must not jump while typing, while a child view opens, or when an
    /// asynchronous result batch arrives.
    pub(crate) fn launcher_height(&self) -> f32 {
        let presentation = self.presentation();
        let child = self.local.mode.is_some()
            || self.detail.is_some()
            || self.setup.is_some()
            || self.home.alias_target.is_some()
            || self.form_open();
        if presentation != Presentation::Expanded || child || !self.engine.query().trim().is_empty()
        {
            return presentation.height();
        }
        let slots = self.result_slots().len() as f32;
        let content = HEADER_HEIGHT
            + FOOTER_HEIGHT
            + self.list_top_inset()
            + crate::views::results::LIST_INSET
            + slots * self.results_row_height();
        // The Action Panel is an overlay anchored to the bottom of the frame, so
        // it only needs the window to be tall enough to hold it — opening it on
        // Home must not stretch the frame to the standard expanded class.
        overlay_height(content, self.panel_height_hint())
    }

    /// Height the open Action Panel needs, or zero when it is closed.
    ///
    /// Mirrors `actions_panel`'s own metrics: header, list padding, 32 px rows,
    /// the action search row and the overlay's 8 px bottom margin.
    pub(crate) fn panel_height_hint(&self) -> f32 {
        self.panel.as_ref().map_or(0., |panel| {
            108. + 32. * panel.visible_entries().len() as f32
        })
    }

    pub(crate) fn sync_launcher_size(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let height = self.launcher_height();
        let request = (height, window.scale_factor());
        if self.home.requested_height == Some(request) {
            return;
        }
        self.home.requested_height = Some(request);
        let handle = cx.entity().downgrade();
        // Native resize can notify GPUI synchronously. Apply it after the view
        // update and reject a superseded request before touching the window.
        window.defer(cx, move |window, cx| {
            let Some(handle) = handle.upgrade() else {
                return;
            };
            let launcher = handle.read(cx);
            if !launcher.visible
                || launcher.home.requested_height != Some(request)
                || launcher.launcher_height() != height
            {
                return;
            }
            #[cfg(windows)]
            if let Some(hwnd) = launcher.native_handle {
                if let Err(error) = ansa_platform_windows::resize_launcher_height(hwnd, height) {
                    eprintln!("Launcher resize: {error}");
                }
                // The native resize updates the viewport asynchronously; pump
                // a few frames so compact-only content (the Favorites strip)
                // is painted into the new region.
                refresh_windows_frames(window, 6);
                return;
            }
            #[cfg(target_os = "macos")]
            if let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(window) {
                if let Err(error) = launcher
                    .native_host
                    .lifecycle
                    .resize_macos_launcher(handle, f64::from(height))
                {
                    eprintln!("Launcher resize: {error}");
                }
                window.refresh();
                return;
            }
            #[cfg(target_os = "linux")]
            if let Some(work) = launcher.native_host.x11_work_area
                && launcher.native_host.lifecycle.backend
                    == ansa_platform_api::host_lifecycle::HostBackend::X11
            {
                let result = launcher.native_host.lifecycle.position_x11_launcher(
                    crate::shell::LAUNCHER_APP_ID,
                    work,
                    f64::from(crate::home::WIDTH) * f64::from(window.scale_factor()),
                    f64::from(height) * f64::from(window.scale_factor()),
                    f64::from(crate::home::EXPANDED_HEIGHT) * f64::from(window.scale_factor()),
                );
                match result {
                    Ok(()) => {
                        window.refresh();
                        return;
                    }
                    Err(error) => eprintln!("Launcher resize anchor: {error}"),
                }
            }
            let mut viewport = window.viewport_size();
            let height = px(height);
            viewport.height = window
                .display(cx)
                .map_or(height, |display| height.min(display.bounds().size.height));
            if window.viewport_size() != viewport {
                window.resize(viewport);
            }
            window.refresh();
        });
    }

    pub(crate) fn refresh_home(&mut self) {
        let run = self.active_script_home_row();
        let running_script = self
            .active_script()
            .map(|(_, script_id)| script_id.to_owned());
        let key = (
            self.registry.catalog_revision(),
            current_hour(),
            run.as_ref().map(|r| r.id.clone()),
        );
        if self.home.model_key.as_ref() != Some(&key) {
            let unavailable: HashSet<_> = self
                .native_entries
                .iter()
                .filter(|app| app.broken.is_some())
                .map(|app| app.id.as_str())
                .collect();
            let model = assemble_home(
                self.registry
                    .commands()
                    .into_iter()
                    .filter(|command| !unavailable.contains(command.id.as_str())),
                &self.home.preferences,
                &self.home.history,
                run,
                key.1,
                running_script.as_deref(),
            );
            self.home.model = model;
            self.home.model_key = Some(key);
        }
    }

    pub(crate) fn home_needs_refresh(&self) -> bool {
        self.home
            .model_key
            .as_ref()
            .is_none_or(|(revision, hour, _)| {
                *revision != self.registry.catalog_revision() || *hour != current_hour()
            })
    }

    pub(crate) fn invalidate_home(&mut self) {
        self.home.model_key = None;
    }

    pub(crate) fn compact_strip_len(&self, window: &Window) -> usize {
        let capacity = ((f32::from(window.viewport_size().width) - 48.) / 40.) as usize;
        self.home
            .model
            .favorites
            .len()
            .min(capacity.clamp(1, STRIP_CAPACITY))
    }

    pub(crate) fn compact_tab(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match self.presentation() {
            Presentation::Expanded => return false,
            Presentation::SearchOnly => {
                self.home.manual = Some(true);
            }
            Presentation::FavoritesStrip => {
                let visible = self.compact_strip_len(window);
                let controls = visible + usize::from(visible < self.home.model.favorites.len());
                let index = self
                    .home
                    .strip_focus
                    .map_or(0, |index| (index + 1).min(controls));
                let next = if forward {
                    (index + 1) % (controls + 1)
                } else {
                    (index + controls) % (controls + 1)
                };
                self.home.strip_focus = next.checked_sub(1);
                if let Some(row) = self
                    .home
                    .strip_focus
                    .and_then(|index| self.home.model.favorites.get(index))
                    && let Some(index) = self
                        .engine
                        .results()
                        .iter()
                        .position(|result| result.id == row.id)
                {
                    self.engine.select_index(index);
                }
            }
        }
        cx.notify();
        true
    }

    pub(crate) fn activate_compact(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.presentation() == Presentation::Expanded {
            return false;
        }
        if let Some(index) = self.home.strip_focus {
            let id = (index < self.compact_strip_len(window))
                .then(|| self.home.model.favorites[index].id.clone());
            self.activate_strip_item(id, window, cx);
        }
        true
    }

    fn activate_strip_item(
        &mut self,
        id: Option<CommandId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing(cx) || self.presentation() != Presentation::FavoritesStrip {
            return;
        }
        self.resync_search();
        if let Some(id) = id {
            if let Some(command) = self
                .home
                .model
                .favorites
                .iter()
                .find(|row| row.id == id)
                .cloned()
            {
                self.execute_root_command(command, window, cx);
            }
        } else {
            self.home.manual = Some(true);
        }
        self.home.strip_focus = None;
        cx.notify();
    }

    pub(crate) fn presentation_control(
        &self,
        expanded: bool,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let label = if expanded {
            "Collapse Home"
        } else {
            "Show Home"
        };
        let glyph = if expanded {
            Icon::ChevronUp
        } else {
            Icon::ChevronDown
        };
        // A restrained icon-only affordance at the trailing edge of the search
        // header. `icon_control` keeps a 28 x 28 hit target even though the
        // glyph is 16 px, and the down/up state mirrors the effective action.
        let button = icon_control("launcher-presentation", glyph, palette.subtle, palette, cx)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_home(window, cx)));
        // The floating tooltip is attached only where the header has room for
        // it. In the compact frame the popup is taller than the window, so GPUI
        // clamps it against the rounded corners and leaves fragments of the
        // previous label behind; the accessible name and the Down Arrow keycap
        // carry the same information there.
        let button = if expanded {
            with_tooltip(button, label)
        } else {
            button
        };
        #[cfg(feature = "upstream-candidate")]
        let button = button.accessibility_label(label);
        button
    }

    pub(crate) fn toggle_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx)
            || !self.engine.query().trim().is_empty()
            || self.local.mode.is_some()
            || self.detail.is_some()
            || self.setup.is_some()
            || self.panel.is_some()
            || self.home.alias_target.is_some()
            || self.form_open()
        {
            return;
        }
        self.home.manual = Some(self.presentation() != Presentation::Expanded);
        self.home.strip_focus = None;
        compat::focus(window, &self.input.focus_handle(cx), cx);
        cx.notify();
    }

    pub(crate) fn compact_favorites(
        &self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let limit = self.compact_strip_len(window);
        let mut strip = div()
            .id("compact-favorites")
            .h(px(STRIP_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_3();
        for (index, command) in self.home.model.favorites.iter().take(limit).enumerate() {
            let title = command.title.clone();
            let tooltip = title.clone();
            let id = command.id.clone();
            let button = control(SharedString::from(format!("compact:{}", id)), palette, cx)
                .border_1()
                .border_color(if self.home.strip_focus == Some(index) {
                    palette.theme.accent
                } else {
                    gpui::transparent_black()
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate_strip_item(Some(id.clone()), window, cx)
                }))
                .child(self.result_artwork(command, 22., palette, window, cx));
            let button = with_tooltip(button, tooltip);
            #[cfg(feature = "upstream-candidate")]
            let button = button.accessibility_label(title);
            #[cfg(not(feature = "upstream-candidate"))]
            let _ = title;
            strip = strip.child(button);
        }
        if limit < self.home.model.favorites.len() {
            let overflow = format!("+{}  More", self.home.model.favorites.len() - limit);
            let button = control("compact-favorite-overflow", palette, cx)
                .border_1()
                .border_color(if self.home.strip_focus == Some(limit) {
                    palette.theme.accent
                } else {
                    gpui::transparent_black()
                })
                .on_click(
                    cx.listener(|this, _, window, cx| this.activate_strip_item(None, window, cx)),
                )
                .child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(21.))
                        .child(overflow.clone()),
                );
            #[cfg(feature = "upstream-candidate")]
            let button = button.accessibility_label(overflow);
            #[cfg(not(feature = "upstream-candidate"))]
            let _ = overflow;
            strip = strip.child(button);
        }
        if let Some(row) = self.home.strip_focus.and_then(|index| {
            self.home
                .model
                .favorites
                .get(index)
                .filter(|_| index < limit)
        }) {
            strip = strip.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(palette.subtle)
                    .child(row.title.clone()),
            );
        }
        strip
    }

    pub(crate) fn open_alias(
        &mut self,
        id: CommandId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_item_editor(id, false, window, cx);
    }

    pub(crate) fn open_item_editor(
        &mut self,
        id: CommandId,
        hotkey: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.home.editing_hotkey = hotkey;
        let bindings = if hotkey {
            &self.home.history.hotkeys
        } else {
            &self.home.history.aliases
        };
        let alias = bindings.get(id.as_str()).cloned().unwrap_or_default();
        self.home.alias_target = Some(id);
        self.action_input.update(cx, |input, cx| {
            input.set_placeholder(
                if hotkey {
                    "For example: Ctrl+Alt+E"
                } else {
                    "Type an alias…"
                },
                cx,
            );
            input.set_value(&alias, window, cx);
        });
        compat::focus(window, &self.action_input.focus_handle(cx), cx);
        cx.notify();
    }

    pub(crate) fn close_alias(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_alias_editor(window, cx);
        compat::focus(window, &self.input.focus_handle(cx), cx);
        cx.notify();
    }

    /// Discards the alias editor without moving focus. Used when hiding.
    pub(crate) fn cancel_alias_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.home.alias_target = None;
        self.home.editing_hotkey = false;
        self.action_input.update(cx, |input, cx| {
            input.set_placeholder("Search actions…", cx);
            input.clear(window, cx);
        });
    }

    pub(crate) fn alias_editor(&self, palette: Palette) -> impl IntoElement {
        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .p_4()
            .flex()
            .flex_col()
            .gap_2()
            .bg(palette.theme.surface)
            .border_b_1()
            .border_color(palette.line)
            .occlude()
            .child(
                Label::new(if self.home.editing_hotkey {
                    "Assign Hotkey"
                } else {
                    "Assign Alias"
                })
                .id("alias-editor-title")
                .line_height(px(21.))
                .text_color(palette.theme.text),
            )
            .child(self.action_input.clone())
            .child(
                Label::new("Enter to save · Leave blank to remove · Esc to cancel")
                    .id("alias-editor-hint")
                    .text_xs()
                    .line_height(px(21.))
                    .text_color(palette.subtle),
            )
    }

    pub(crate) fn save_alias(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.home.alias_target.clone() else {
            return;
        };
        if !self
            .registry
            .commands_except(ALIAS_PROVIDER)
            .into_iter()
            .any(|command| command.id == id)
        {
            self.close_alias(window, cx);
            self.notify_collection("This command is no longer available".into(), cx);
            return;
        }
        let alias = self.action_input.read(cx).text().trim();
        if self.home.editing_hotkey {
            let value = alias.to_owned();
            match self.save_item_hotkey(id, &value, window, cx) {
                Ok(()) => {
                    self.close_alias(window, cx);
                    self.notify_collection("Hotkey updated".into(), cx);
                }
                Err(error) => self.notify_collection(error, cx),
            }
            return;
        }
        if !alias.is_empty()
            && SettingKey::AliasPrefix
                .validate_value(&SettingValue::AliasPrefix(alias.to_owned()))
                .is_err()
        {
            self.notify_collection(
                "Use letters, digits, periods, underscores or hyphens (up to 32 characters)".into(),
                cx,
            );
            return;
        }
        if !alias.is_empty()
            && self.registry.commands().into_iter().any(|command| {
                command.id != id
                    && command
                        .alias
                        .as_ref()
                        .is_some_and(|value| value.eq_ignore_ascii_case(alias))
            })
        {
            self.notify_collection("Another command already uses this alias".into(), cx);
            return;
        }
        let mut next = self.home.history.clone();
        if alias.is_empty() {
            next.aliases.remove(id.as_str());
        } else {
            next.aliases.insert(id.to_string(), alias.to_owned());
        }
        match self.save_history(next) {
            Ok(()) => {
                self.home.alias_catalog_revision = Some(0);
                self.resync_search();
                self.close_alias(window, cx);
                self.notify_collection("Alias updated".into(), cx);
            }
            Err(error) => self.notify_collection(error, cx),
        }
    }

    pub(crate) fn is_launcher_settings(&self) -> bool {
        self.detail
            .as_deref()
            .and_then(|detail| detail.lines().next())
            == Some(SETTINGS_TITLE)
    }

    pub(crate) fn move_launcher_settings_focus(
        &mut self,
        delta: i32,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_launcher_settings() {
            return false;
        }
        self.home.settings_focus =
            (self.home.settings_focus as i32 + delta).clamp(0, SETTINGS.len() as i32 - 1) as usize;
        let row = self.home.settings_focus.saturating_sub(1);
        self.home.settings_scroll.scroll_to_item(row + 1);
        cx.notify();
        true
    }

    pub(crate) fn activate_launcher_setting(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.is_launcher_settings() {
            return false;
        }
        self.update_launcher_setting(SETTINGS[self.home.settings_focus], window, cx);
        true
    }

    fn update_launcher_setting(
        &mut self,
        setting: PreferenceControl,
        #[cfg_attr(not(windows), allow(unused_variables))] window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut next = self.home.preferences.clone();
        match setting {
            PreferenceControl::Compact => next.window_mode = WindowMode::Compact,
            PreferenceControl::Expanded => next.window_mode = WindowMode::Expanded,
            PreferenceControl::Strip => next.compact_favorites = !next.compact_favorites,
            PreferenceControl::Navigation => next.expand_on_navigation = !next.expand_on_navigation,
            PreferenceControl::Favorites => next.show_favorites = !next.show_favorites,
            PreferenceControl::Suggestions => next.show_suggestions = !next.show_suggestions,
            PreferenceControl::Commands => next.show_commands = !next.show_commands,
            PreferenceControl::Runs => next.show_active_runs = !next.show_active_runs,
            PreferenceControl::Usage => next.learn_usage = !next.learn_usage,
            PreferenceControl::WindowsKey => next.bare_win = !next.bare_win,
            PreferenceControl::Reset => {
                next.reset = match next.reset {
                    RootReset::Immediate => RootReset::After15Seconds,
                    RootReset::After15Seconds => RootReset::After30Seconds,
                    RootReset::After30Seconds => RootReset::After60Seconds,
                    RootReset::After60Seconds => RootReset::Remember,
                    RootReset::Remember => RootReset::Immediate,
                }
            }
            PreferenceControl::ClearUsage => {
                self.reset_ranking(None, cx);
                return;
            }
            PreferenceControl::RemoveMissing => {
                self.refresh_home();
                let mut history = self.home.history.clone();
                history.favorites.retain(|id| {
                    self.home
                        .model
                        .favorites
                        .iter()
                        .any(|row| row.id.as_str() == id)
                });
                self.commit_history(history, "Unavailable Favorites removed", cx);
                return;
            }
        }
        let persisted = self.driver.as_ref().map(|driver| {
            driver.set_setting(
                SettingKey::LauncherPreferences,
                &SettingValue::LauncherPreferences(next.clone()),
                self.home.preference_revision,
            )
        });
        let revision = match persisted {
            Some(Ok(revision)) => Some(revision),
            Some(Err(error)) => {
                self.notify_collection(format!("Could not save launcher preferences: {error}"), cx);
                return;
            }
            None if self.smoke_fixture => None,
            None => {
                self.notify_collection("Launcher storage is unavailable".into(), cx);
                return;
            }
        };
        if let Some(revision) = revision {
            self.home.preference_revision = Some(revision);
        }
        self.home.preferences = next;
        #[cfg(windows)]
        self.sync_win_tap(window, cx);
        self.home.manual = None;
        self.apply_history();
        self.resync_search();
        cx.notify();
    }

    pub(crate) fn launcher_settings(
        &self,
        status: &SettingsSummary,
        palette: Palette,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let preferences = &self.home.preferences;
        let theme = palette.theme;
        let mode_card = |index: usize,
                         title: &'static str,
                         detail: &'static str,
                         mode: WindowMode| {
            let active = preferences.window_mode == mode;
            let card = control(
                if mode == WindowMode::Compact {
                    "default-compact"
                } else {
                    "default-expanded"
                },
                palette,
                cx,
            )
            .h(px(64.))
            .flex_1()
            .px_3()
            .rounded(px(10.))
            .border_1()
            .border_color(if self.home.settings_focus == index {
                theme.accent
            } else if active {
                palette.line
            } else {
                theme.border
            })
            .when(active, |el| el.bg(theme.surface_raised))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.home.settings_focus = index;
                this.activate_launcher_setting(window, cx);
            }))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_start()
                    .gap_3()
                    .child(mode_preview(mode, palette))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(21.))
                                    .text_color(if active { theme.text } else { theme.muted_text })
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .text_color(palette.subtle)
                                    .child(detail),
                            ),
                    ),
            );
            #[cfg(feature = "upstream-candidate")]
            let card = card.accessibility_label(title).aria_selected(active);
            card
        };

        let content = div()
            .id("launcher-settings")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.home.settings_scroll)
            .px_6()
            .pb_5()
            .pt_4()
            .child(
                Label::new("Launcher Window")
                    .id("launcher-settings-title")
                    .text_size(px(17.))
                    .line_height(px(21.))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text),
            )
            .child(
                Label::new("How ANSA opens, and what Home shows.")
                    .id("launcher-settings-subtitle")
                    .mt_1()
                    .text_size(px(12.))
                    .line_height(px(21.))
                    .text_color(palette.subtle),
            )
            .child(
                div()
                    .mt_4()
                    .flex()
                    .gap_2()
                    .child(mode_card(
                        0,
                        "Compact",
                        "Header and favorites only",
                        WindowMode::Compact,
                    ))
                    .child(mode_card(
                        1,
                        "Expanded",
                        "Full Home and results",
                        WindowMode::Expanded,
                    )),
            );

        let group = |title: &'static str, range: std::ops::Range<usize>| {
            let mut group = div().flex().flex_col();
            group = group.child(settings_group_label(title, palette));
            for index in range {
                let setting = SETTINGS[index];
                let (label, value) = setting.text(preferences);
                let row = control(
                    SharedString::from(format!("launcher-preference-{index}")),
                    palette,
                    cx,
                )
                .w_full()
                .h(px(32.))
                .px(px(8.))
                .rounded(px(7.))
                .border_1()
                .border_color(if self.home.settings_focus == index {
                    theme.accent
                } else {
                    gpui::transparent_black()
                })
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.home.settings_focus = index;
                    this.activate_launcher_setting(window, cx);
                }))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.))
                        .child(div().text_size(px(12.5)).line_height(px(21.)).child(label))
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(21.))
                                .text_color(palette.subtle)
                                .child(value),
                        ),
                );
                #[cfg(feature = "upstream-candidate")]
                let row = row.accessibility_label(format!("{label}: {value}"));
                group = group.child(row);
            }
            group
        };

        // One compact fact per line instead of a diagnostics essay. The full
        // capability text lives in the About command.
        let mut facts = div().flex().flex_col();
        facts = facts.child(settings_group_label("Integration", palette));
        for (label, value) in [
            ("Applications", &status.applications),
            ("Summon", &status.summon),
            ("Appearance", &status.appearance),
            ("Vault", &status.vault),
            ("Storage", &status.storage),
        ] {
            facts = facts.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(24.))
                    .px(px(8.))
                    .gap_3()
                    .text_size(px(12.))
                    .child(div().text_color(palette.subtle).child(label))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_align(gpui::TextAlign::Right)
                            .text_color(theme.muted_text)
                            .child(value.clone()),
                    ),
            );
        }

        content.child(
            div()
                .mt_4()
                .flex()
                .gap_6()
                .items_start()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(group("Home", 2..7))
                        .child(group("Maintenance", 10..SETTINGS.len())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_4()
                        .child(group("Behavior", 7..10))
                        .child(facts),
                ),
        )
    }

    pub(crate) fn home_results(&mut self) -> Vec<Command> {
        self.refresh_home();
        self.home.model.rows.clone()
    }

    /// The visual slot list for the current results.
    ///
    /// Empty-query Home sections come from the Home model. A non-empty query is
    /// partitioned by [`result_groups`], which preserves the ranked order, so
    /// grouping can never demote a strong match below a weaker one in the same
    /// section.
    pub(crate) fn result_slots(&self) -> Vec<result_groups::ResultSlot> {
        if !self.engine.query().trim().is_empty() {
            // Search results stay one ranked list under a single heading: the
            // ranking already puts the best match first, and extra section
            // headings only pushed relevant rows apart.
            return (0..self.engine.results().len())
                .map(result_groups::ResultSlot::Row)
                .collect();
        }
        let headings = self
            .home
            .model
            .headings
            .iter()
            .map(|(first, section)| (*first, section.label()))
            .collect::<Vec<_>>();
        result_groups::home_slots(self.engine.results().len(), &headings)
    }

    /// Slot index that owns `index`, used to scroll a selected row into view.
    pub(crate) fn results_slot(&self, index: usize) -> usize {
        self.result_slots()
            .iter()
            .position(|slot| *slot == result_groups::ResultSlot::Row(index))
            .unwrap_or(index)
    }

    /// The first row a user can see, which is not necessarily rank 0 once the
    /// results are grouped: sections are emitted in a fixed hierarchy, so the
    /// top-ranked row may live in a later section.
    pub(crate) fn first_result_row(&self) -> Option<usize> {
        self.result_slots().into_iter().find_map(|slot| match slot {
            result_groups::ResultSlot::Row(index) => Some(index),
            result_groups::ResultSlot::Heading(_) => None,
        })
    }

    pub(crate) fn on_launcher_hidden(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.home.hidden_at = Some(Instant::now());
        if self.home.alias_target.is_some() {
            self.cancel_alias_editor(window, cx);
        }
        self.home.strip_focus = None;
        // A hidden recorder must not keep capturing the keyboard, and setup
        // itself survives the dismissal so the next summon returns to it.
        if let Some(setup) = self.setup.as_mut()
            && setup.recording
        {
            setup.recording = false;
            setup.set_message("");
        }
        crate::recorder::stop();
        if self.home.preferences.reset == RootReset::Immediate {
            self.reset_launcher_root(window, cx);
        }
    }

    pub(crate) fn on_launcher_summon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hidden_at) = self.home.hidden_at.take()
            && self.home.preferences.reset.is_due(hidden_at.elapsed())
        {
            self.reset_launcher_root(window, cx);
        }
        self.engine.begin_invocation();
        self.resync_search();
        self.home.requested_height = None;
    }

    pub(crate) fn dismissal_blocked(&self, cx: &App) -> bool {
        self.is_composing(cx)
            || self
                .local
                .form
                .as_ref()
                .is_some_and(|form| form.choosing_path || form.confirming_discard)
    }

    pub(crate) fn restore_launcher_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.setup.is_some() {
            compat::focus(window, &self.setup_focus, cx);
            return;
        }
        #[cfg(windows)]
        if self.local.window_config.editor.is_some() {
            if !self
                .form_inputs
                .iter()
                .any(|input| input.focus_handle(cx).is_focused(window))
            {
                self.window_editor_tab(true, window, cx);
            }
            return;
        }
        if let Some(form) = &self.local.form {
            compat::focus(window, &self.form_inputs[form.focus].focus_handle(cx), cx);
        } else {
            self.focus_feature_search(window, cx);
        }
    }

    fn reset_launcher_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if self.local.window_config.editor.is_some() {
            return;
        }
        if self.form_open() || self.is_composing(cx) {
            return;
        }
        // Setup is its own flow: dismissing and re-summoning the launcher must
        // not silently throw away the step the user was on.
        if self.setup.is_some() {
            return;
        }
        self.setup_generation = self.setup_generation.wrapping_add(1);
        self.home.manual = None;
        self.home.settings_focus = 0;
        self.detail = None;
        self.engine.clear_selection();
        self.input.update(cx, |input, cx| input.clear(window, cx));
        self.on_input_changed("", window, cx);
    }

    pub(crate) fn load_launcher_preferences(
        &mut self,
        prefs: Option<ansa_storage::SettingSnapshot>,
        history: Option<ansa_storage::SettingSnapshot>,
    ) {
        if let Some(snapshot) = prefs
            && let SettingValue::LauncherPreferences(value) = snapshot.value
        {
            self.home.preferences = value;
            self.home.preference_revision = snapshot.revision;
        }
        if let Some(snapshot) = history
            && let SettingValue::LauncherHistory(value) = snapshot.value
        {
            self.home.history = value;
            self.home.history_revision = snapshot.revision;
        }
        self.apply_history();
    }

    fn apply_history(&mut self) {
        let mut signals = SearchSignals::new();
        for id in &self.home.history.favorites {
            if let Ok(id) = CommandId::parse(id.as_str()) {
                signals.set_favorite(&id, true);
            }
        }
        if self.home.preferences.learn_usage {
            for (id, usage) in &self.home.history.usage {
                if let Ok(id) = CommandId::parse(id.as_str()) {
                    signals.restore_use(id, usage.count, usage.last_used_hour);
                }
            }
            signals.advance_clock(current_hour());
        }
        self.engine.replace_signals(signals);
        self.home.model_key = None;
    }

    pub(crate) fn sync_alias_provider(&mut self) {
        let revision = self.registry.catalog_revision();
        if self.home.alias_catalog_revision == Some(revision)
            || (self.home.history.aliases.is_empty() && self.home.alias_catalog_revision.is_none())
        {
            return;
        }
        // Resolve from the base snapshots; aliases never outlive the underlying item.
        let mut seen = HashSet::new();
        let commands = self
            .registry
            .commands_except(ALIAS_PROVIDER)
            .into_iter()
            .filter_map(|command| {
                let alias = self.home.history.aliases.get(command.id.as_str())?;
                seen.insert(command.id.clone())
                    .then(|| command.clone().with_alias(alias.as_str()))
            })
            .collect();
        self.registry
            .register_provider(ansa_alpha::FeatureCommandProvider::new(
                ALIAS_PROVIDER,
                i32::MIN,
                commands,
            ));
        self.home.alias_catalog_revision = Some(self.registry.catalog_revision());
    }

    pub(crate) fn launcher_history(&self) -> &LauncherHistory {
        &self.home.history
    }

    pub(crate) fn save_history(&mut self, next: LauncherHistory) -> Result<(), String> {
        let persisted = self.driver.as_ref().map(|driver| {
            driver.set_setting(
                SettingKey::LauncherHistory,
                &SettingValue::LauncherHistory(next.clone()),
                self.home.history_revision,
            )
        });
        let revision = match persisted {
            Some(Ok(revision)) => Some(revision),
            Some(Err(error)) => return Err(error.to_string()),
            None if self.smoke_fixture => None,
            None => return Err("Launcher storage is unavailable".into()),
        };
        if let Some(revision) = revision {
            self.home.history_revision = Some(revision);
        }
        self.home.history = next;
        self.apply_history();
        Ok(())
    }

    pub(crate) fn migrate_window_favorites(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if self.home.history.migrated_window_favorites || ids.is_empty() {
            return;
        }
        let mut next = self.home.history.clone();
        for id in ids {
            if !next.favorites.contains(&id) {
                next.favorites.push(id);
            }
        }
        next.migrated_window_favorites = true;
        if let Err(error) = self.save_history(next) {
            self.notify_collection(format!("Could not migrate window Favorites: {error}"), cx);
        }
    }

    pub(crate) fn record_launcher_use(&mut self, id: &CommandId, cx: &mut Context<Self>) {
        if !self.home.preferences.learn_usage {
            return;
        }
        let hour = current_hour();
        let mut next = self.home.history.clone();
        let usage = next.usage.entry(id.to_string()).or_insert(LauncherUse {
            count: 0,
            last_used_hour: hour,
        });
        if suggestion_score(*usage, hour) == 0 {
            usage.count = 0;
        }
        usage.count = usage.count.saturating_add(1).min(MAX_USAGE_SIGNAL);
        usage.last_used_hour = hour;
        if next.usage.len() > USAGE_CAPACITY {
            let oldest = next
                .usage
                .iter()
                .filter(|(key, _)| key.as_str() != id.as_str())
                .min_by_key(|(_, usage)| usage.last_used_hour)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                next.usage.remove(&oldest);
            }
        }
        if let Err(error) = self.save_history(next) {
            if self.driver.is_some() {
                self.notify_collection(format!("Could not update launcher usage: {error}"), cx);
            }
            return;
        }
        self.resync_search();
    }

    pub(crate) fn favorite_neighbors(&self, id: &CommandId) -> (Option<String>, Option<String>) {
        let favorites = &self.home.model.favorites;
        let Some(index) = favorites.iter().position(|row| &row.id == id) else {
            return (None, None);
        };
        (
            index.checked_sub(1).map(|i| favorites[i].id.to_string()),
            favorites.get(index + 1).map(|row| row.id.to_string()),
        )
    }

    pub(crate) fn change_favorite(
        &mut self,
        id: &CommandId,
        direction: i32,
        cx: &mut Context<Self>,
    ) {
        self.refresh_home();
        let (up, down) = self.favorite_neighbors(id);
        let mut next = self.home.history.clone();
        let message = if direction == 0 {
            if next.toggle_favorite(id.as_str()) {
                "Added to Favorites"
            } else {
                "Removed from Favorites"
            }
        } else {
            let neighbor = if direction < 0 { up } else { down };
            if !neighbor
                .as_deref()
                .is_some_and(|neighbor| next.swap_favorites(id.as_str(), neighbor))
            {
                return;
            }
            "Favorite moved"
        };
        self.commit_history(next, message, cx);
    }

    pub(crate) fn reset_ranking(&mut self, id: Option<&CommandId>, cx: &mut Context<Self>) {
        let mut next = self.home.history.clone();
        if let Some(id) = id {
            next.usage.remove(id.as_str());
        } else {
            next.usage.clear();
        }
        self.commit_history(next, "Learned rankings cleared", cx);
    }

    pub(crate) fn has_learned_ranking(&self, id: &CommandId) -> bool {
        self.home.history.usage.contains_key(id.as_str())
    }

    fn commit_history(&mut self, next: LauncherHistory, message: &str, cx: &mut Context<Self>) {
        match self.save_history(next) {
            Ok(()) => {
                self.resync_search();
                #[cfg(windows)]
                self.update_window_catalog();
                self.notify_collection(message.to_owned(), cx);
            }
            Err(error) => self.notify_collection(error, cx),
        }
        cx.notify();
    }
}

#[derive(Clone, Copy)]
enum PreferenceControl {
    Compact,
    Expanded,
    Strip,
    Navigation,
    Favorites,
    Suggestions,
    Commands,
    Runs,
    Usage,
    WindowsKey,
    Reset,
    ClearUsage,
    RemoveMissing,
}

/// Tab order for the settings page. Indices are the focus ids, so this order is
/// exactly the visual order; the groups below slice it.
const SETTINGS: [PreferenceControl; 13] = {
    use PreferenceControl::*;
    [
        Compact,
        Expanded,
        Strip,
        Favorites,
        Suggestions,
        Commands,
        Runs,
        Navigation,
        Usage,
        WindowsKey,
        Reset,
        ClearUsage,
        RemoveMissing,
    ]
};

impl PreferenceControl {
    fn text(self, prefs: &LauncherPreferences) -> (&'static str, &'static str) {
        let toggle = |enabled| if enabled { "On" } else { "Off" };
        match self {
            Self::Compact => ("Compact", ""),
            Self::Expanded => ("Expanded", ""),
            Self::Strip => ("Favorites strip", toggle(prefs.compact_favorites)),
            Self::Navigation => ("Expand on Down Arrow", toggle(prefs.expand_on_navigation)),
            Self::Favorites => ("Favorites section", toggle(prefs.show_favorites)),
            Self::Suggestions => ("Suggestions section", toggle(prefs.show_suggestions)),
            Self::Commands => ("Commands section", toggle(prefs.show_commands)),
            Self::Runs => ("Active runs section", toggle(prefs.show_active_runs)),
            Self::Usage => ("Learn from usage", toggle(prefs.learn_usage)),
            Self::WindowsKey => ("Windows key tap", toggle(prefs.bare_win)),
            Self::Reset => (
                "Reset to root search",
                match prefs.reset {
                    RootReset::Immediate => "Immediate",
                    RootReset::After15Seconds => "15 s",
                    RootReset::After30Seconds => "30 s",
                    RootReset::After60Seconds => "60 s",
                    RootReset::Remember => "Remember",
                },
            ),
            Self::ClearUsage => ("Clear learned rankings", "Clear"),
            Self::RemoveMissing => ("Remove unavailable favorites", "Remove"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ansa_domain::SearchRole;

    fn item(id: &str, title: &str) -> Command {
        Command::new(
            CommandId::parse(id).unwrap(),
            title,
            CommandKind::Feature {
                namespace: id.split_once(':').unwrap().0.into(),
            },
        )
    }

    #[test]
    fn first_use_uses_available_curated_commands_and_no_other_rows() {
        let commands = [
            item("script:manage", "Scripts"),
            item("window:left-half", "Left Half"),
            item("script:private", "Private"),
            item("snippet:manage", "Snippets"),
        ];
        let home = assemble_home(
            commands.iter(),
            &LauncherPreferences::default(),
            &LauncherHistory::default(),
            None,
            0,
            None,
        );
        assert_eq!(home.headings, [(0, Section::Commands)]);
        assert_eq!(
            home.rows
                .iter()
                .map(|r| r.title.as_str())
                .collect::<Vec<_>>(),
            ["Snippets", "Scripts"]
        );

        let empty = assemble_home(
            std::iter::empty::<&Command>(),
            &LauncherPreferences::default(),
            &LauncherHistory::default(),
            None,
            0,
            None,
        );
        assert!(empty.rows.is_empty() && empty.headings.is_empty());
    }

    #[test]
    fn favorites_resolve_by_identity_in_order_and_do_not_leak_into_other_sections() {
        let commands = [
            item("script:manage", "Scripts"),
            item("snippet:hello", "Renamed").with_subtitle("private contents"),
            item("snippet:other", "Old name"),
            item("window:23", "Live window").with_search_role(SearchRole::OpenWindow),
            item("clipboard:1", "Copied content"),
        ];
        let history = LauncherHistory {
            favorites: [
                "snippet:deleted",
                "snippet:hello",
                "script:manage",
                "snippet:hello",
                "window:23",
                "clipboard:1",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            usage: [(
                "snippet:hello".into(),
                LauncherUse {
                    count: 5,
                    last_used_hour: 60,
                },
            )]
            .into(),
            ..Default::default()
        };
        let home = assemble_home(
            commands.iter(),
            &LauncherPreferences::default(),
            &history,
            None,
            60,
            None,
        );
        assert_eq!(home.headings, [(0, Section::Favorites)]);
        assert_eq!(
            home.rows
                .iter()
                .map(|r| r.title.as_str())
                .collect::<Vec<_>>(),
            ["Renamed", "Scripts"]
        );
        assert!(home.rows.iter().all(|r| r.subtitle.is_none()));
    }

    #[test]
    fn suggestions_rank_frequency_recency_and_equal_scores_deterministically() {
        let commands = [
            item("script:c", "C"),
            item("script:a", "A"),
            item("script:b", "B"),
            item("script:expired", "Expired"),
        ];
        let mut history = LauncherHistory::default();
        for (id, count, last_used_hour) in [
            ("script:c", 1, 500),
            ("script:b", 9, 490),
            ("script:a", 9, 490),
            ("script:expired", 100, 0),
            ("script:removed", 50, 500),
        ] {
            history.usage.insert(
                id.into(),
                LauncherUse {
                    count,
                    last_used_hour,
                },
            );
        }
        let home = assemble_home(
            commands.iter(),
            &LauncherPreferences::default(),
            &history,
            None,
            500,
            None,
        );
        assert_eq!(home.headings, [(0, Section::Suggestions)]);
        assert_eq!(
            home.rows
                .iter()
                .map(|r| r.title.as_str())
                .collect::<Vec<_>>(),
            ["A", "B", "C"]
        );
        assert!(
            suggestion_score(history.usage["script:b"], 600)
                < suggestion_score(history.usage["script:b"], 500)
        );
        history.usage.clear();
        assert!(
            assemble_home(
                commands.iter(),
                &LauncherPreferences::default(),
                &history,
                None,
                500,
                None
            )
            .rows
            .is_empty()
        );
    }

    #[test]
    fn active_run_and_section_headings_do_not_change_selectable_indices() {
        let commands = [
            item("script:manage", "Scripts"),
            item("snippet:manage", "Snippets"),
        ];
        let history = LauncherHistory {
            favorites: vec!["script:manage".into()],
            ..Default::default()
        };
        let run = item("launcher-run:10", "Backup").with_subtitle("Running");
        let model = assemble_home(
            commands.iter(),
            &LauncherPreferences::default(),
            &history,
            Some(run.clone()),
            10,
            None,
        );
        assert_eq!(
            model.headings,
            [
                (0, Section::Runs),
                (1, Section::Favorites),
                (2, Section::Commands)
            ]
        );
        let layout = result_groups::home_slots(
            model.rows.len(),
            &model
                .headings
                .iter()
                .map(|(first, section)| (*first, section.label()))
                .collect::<Vec<_>>(),
        );
        assert_eq!(
            layout.first(),
            Some(&result_groups::ResultSlot::Heading("Active Runs"))
        );
        assert_eq!(layout.get(1), Some(&result_groups::ResultSlot::Row(0)));
        assert_eq!(
            layout
                .iter()
                .filter(|slot| matches!(slot, result_groups::ResultSlot::Row(_)))
                .count(),
            model.rows.len(),
            "every row appears exactly once, headings are not selectable"
        );
        let prefs = LauncherPreferences {
            show_active_runs: false,
            ..Default::default()
        };
        let hidden = assemble_home(commands.iter(), &prefs, &history, Some(run), 10, None);
        assert_eq!(
            hidden.headings,
            [(0, Section::Favorites), (1, Section::Commands)]
        );
    }

    #[test]
    fn a_running_script_is_not_repeated_as_a_suggestion() {
        let commands = [
            item("script:backup", "Backup"),
            item("script:other", "Other"),
        ];
        let mut history = LauncherHistory::default();
        history.usage.insert(
            "script:backup".into(),
            LauncherUse {
                count: 20,
                last_used_hour: 100,
            },
        );
        history.usage.insert(
            "script:other".into(),
            LauncherUse {
                count: 1,
                last_used_hour: 99,
            },
        );
        let run = item("launcher-run:7", "Backup");
        let model = assemble_home(
            commands.iter(),
            &LauncherPreferences::default(),
            &history,
            Some(run),
            100,
            Some("backup"),
        );
        assert_eq!(
            model
                .rows
                .iter()
                .map(|row| row.title.as_str())
                .collect::<Vec<_>>(),
            ["Backup", "Other"]
        );
        assert_eq!(
            model.headings,
            [(0, Section::Runs), (1, Section::Suggestions)]
        );
        let without_run = assemble_home(
            commands.iter(),
            &LauncherPreferences::default(),
            &history,
            None,
            100,
            None,
        );
        assert_eq!(
            without_run
                .rows
                .iter()
                .map(|row| row.title.as_str())
                .collect::<Vec<_>>(),
            ["Backup", "Other"]
        );
    }

    #[test]
    fn presentation_is_derived_from_the_current_interaction() {
        use Presentation::*;
        use WindowMode::{Compact, Expanded as DefaultExpanded};
        let derive = Presentation::derive;
        assert_eq!(
            derive(Compact, false, false, false, None, false),
            SearchOnly
        );
        assert_eq!(
            derive(Compact, false, false, false, None, true),
            FavoritesStrip
        );
        assert_eq!(derive(Compact, true, false, false, None, false), Expanded);
        assert_eq!(derive(Compact, false, true, false, None, false), Expanded);
        assert_eq!(derive(Compact, false, false, true, None, false), Expanded);
        assert_eq!(
            derive(Compact, false, false, false, Some(true), false),
            Expanded
        );
        assert_eq!(
            derive(DefaultExpanded, false, false, false, None, false),
            Expanded
        );
        assert_eq!(
            derive(DefaultExpanded, false, false, false, Some(false), false),
            SearchOnly
        );
        assert_eq!(
            derive(DefaultExpanded, true, false, false, Some(false), false),
            Expanded
        );
    }

    /// The Action Panel is an expansion reason but not a height class: over a
    /// tall Home it must not grow the frame at all.
    #[test]
    fn the_action_panel_only_widens_home_as_far_as_the_overlay_needs() {
        // A tall enough Home is not grown at all by opening the panel, which is
        // the regression this guards: Ctrl+K used to jump to the 552 class.
        assert_eq!(overlay_height(392., 0.), 392.);
        assert_eq!(overlay_height(392., 236.), 392.);
        // A short Home grows to hold the overlay, no further.
        assert_eq!(overlay_height(240., 300.), 300.);
        // Bounds still apply at both ends.
        assert_eq!(overlay_height(100., 0.), HOME_MIN_HEIGHT);
        assert_eq!(overlay_height(900., 0.), EXPANDED_HEIGHT);
        // Overlay hints mirror the panel metrics: 108 px of chrome, 32 px rows,
        // so a four-action panel (236 px) still fits a minimum-height Home.
        assert_eq!(overlay_height(240., 108. + 32. * 4.), 240.);
        assert_eq!(overlay_height(240., 108. + 32. * 6.), 300.);
    }

    /// Walks the interaction sequence the launcher actually performs rather
    /// than checking isolated booleans: the saved preference is an input to
    /// every step and is never written by a temporary reason.
    #[test]
    fn query_lifecycle_keeps_the_saved_preference_and_anchored_heights() {
        use Presentation::*;
        use WindowMode::Compact;
        let saved = Compact;
        // Empty root, no expansion reason.
        assert_eq!(
            Presentation::derive(saved, false, false, false, None, false),
            SearchOnly
        );
        // First typed character.
        assert_eq!(
            Presentation::derive(saved, true, false, false, None, false),
            Expanded
        );
        // Clearing the query also clears manual expansion in `on_input_changed`,
        // so the launcher returns to its compact frame.
        assert_eq!(
            Presentation::derive(saved, false, false, false, None, false),
            SearchOnly
        );
        // Down Arrow / Show Home.
        assert_eq!(
            Presentation::derive(saved, false, false, false, Some(true), false),
            Expanded
        );
        // Collapse Home.
        assert_eq!(
            Presentation::derive(saved, false, false, false, Some(false), false),
            SearchOnly
        );
        // Manual Home followed by typing: the typed reason survives even after
        // a later manual collapse is recorded.
        assert_eq!(
            Presentation::derive(saved, true, false, false, Some(false), false),
            Expanded
        );
        // Command view, editor and Action Panel are expansion reasons of their own.
        assert_eq!(
            Presentation::derive(saved, false, true, false, Some(false), false),
            Expanded
        );
        assert_eq!(
            Presentation::derive(saved, false, false, true, Some(false), false),
            Expanded
        );
        // Returning to root search with every temporary reason gone.
        assert_eq!(
            Presentation::derive(saved, false, false, false, None, false),
            SearchOnly
        );
        // A zero-result query is still a query: it stays expanded.
        assert_eq!(
            Presentation::derive(saved, true, false, false, None, false),
            Expanded
        );

        // Only height changes between presentations; the header token is a
        // single shared constant, so the search bar cannot move.
        assert!(Expanded.height() > SearchOnly.height());
        assert!(FavoritesStrip.height() > SearchOnly.height());
        assert!(FavoritesStrip.height() < Expanded.height());
        assert_eq!(
            SearchOnly.height(),
            HEADER_HEIGHT + 2.,
            "compact height is the header plus the one-pixel panel border"
        );
    }

    #[test]
    fn identical_home_rows_cannot_repeat_a_command() {
        let command = Command::new(
            CommandId::parse("app:repeat").expect("valid id"),
            "Repeat",
            CommandKind::Application {
                path: "/usr/bin/repeat".into(),
            },
        );
        let mut history = LauncherHistory {
            favorites: vec!["app:repeat".into(), "app:repeat".into()],
            ..LauncherHistory::default()
        };
        history.usage.insert(
            "app:repeat".into(),
            LauncherUse {
                count: 4,
                last_used_hour: 100,
            },
        );
        let model = assemble_home(
            std::iter::once(&command),
            &LauncherPreferences::default(),
            &history,
            None,
            101,
            None,
        );
        let ids = model
            .rows
            .iter()
            .map(|row| row.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ids.iter().filter(|id| **id == "app:repeat").count(), 1);
        assert_eq!(ids, ["app:repeat"]);
    }
}
