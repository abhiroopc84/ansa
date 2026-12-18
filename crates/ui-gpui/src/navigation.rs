//! Selection, the action panel, Escape and Tab focus movement.
//!
//! Navigation never executes a command directly. It changes selection or
//! routes an action id to `dispatch`, which owns command execution.
use crate::*;

pub(crate) fn action_slug(id: ActionId) -> &'static str {
    match id {
        ActionId::Primary => "primary",
        ActionId::CopyTarget => "copy-target",
        ActionId::ToggleFavorite => "toggle-favorite",
        ActionId::MoveFavoriteUp => "move-favorite-up",
        ActionId::MoveFavoriteDown => "move-favorite-down",
        ActionId::AssignAlias => "assign-alias",
        ActionId::AssignHotkey => "assign-hotkey",
        ActionId::EditScript => "edit-script",
        ActionId::ResetRanking => "reset-ranking",
        ActionId::CancelRun => "cancel-run",
        ActionId::ConfigureWindowCommand => "configure-window-command",
        ActionId::DuplicateWindowCommand => "duplicate-window-command",
        ActionId::WindowManagementSettings => "window-management-settings",
    }
}

impl Launcher {
    pub(crate) fn navigate(&mut self, delta: i32, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        if self.home.alias_target.is_some() {
            return;
        }
        if self.presentation() != crate::home::Presentation::Expanded {
            if delta > 0 && self.home.preferences.expand_on_navigation {
                self.home.manual = Some(true);
                self.home.strip_focus = None;
                self.engine.select_index(0);
                self.scroll.scroll_to_item(0, ScrollStrategy::Top);
                cx.notify();
            }
            return;
        }
        if let Some(panel) = &mut self.panel {
            panel.move_selection(delta);
            cx.notify();
            return;
        }
        if self.setup.is_some() {
            return;
        }
        if self.clipboard_menu_open() {
            self.clipboard_menu_navigate(delta);
            cx.notify();
            return;
        }
        if self.move_placeholder(delta, cx) {
            return;
        }
        if self.form_open() {
            return;
        }
        if self.feature_menu_open() {
            self.feature_menu_navigate(delta);
            cx.notify();
            return;
        }
        if self.local.mode.is_some() {
            self.feature_navigate(delta, cx);
            cx.notify();
            return;
        }
        if self.emoji_query.is_some() {
            let len = self.emoji_results.len();
            if len > 0 {
                let current = self.emoji_selected.min(len - 1) as i32;
                self.emoji_selected = (current + delta).clamp(0, len as i32 - 1) as usize;
                self.emoji_scroll
                    .scroll_to_item(self.emoji_selected, ScrollStrategy::Center);
                #[cfg(feature = "upstream-candidate")]
                {
                    self.selection_announcement =
                        self.emoji_results.get(self.emoji_selected).map(|hit| {
                            format!(
                                "{}, emoji {} of {}",
                                hit.accessible_name,
                                self.emoji_selected + 1,
                                len
                            )
                        });
                }
            }
            cx.notify();
            return;
        }
        if self.detail.is_some()
            || matches!(route_query(self.engine.query()), QueryRoute::Calculator(_))
        {
            return;
        }
        self.engine.move_selection(delta);
        #[cfg(feature = "upstream-candidate")]
        self.announce_selection();
        if let Some(index) = self.engine.selected_index() {
            self.scroll
                .scroll_to_item(self.results_slot(index), ScrollStrategy::Center);
        }
        cx.notify();
    }

    /// Moves selection to the first row, mirroring [`Launcher::navigate`]'s
    /// surface guards.
    pub(crate) fn navigate_first(&mut self, cx: &mut Context<Self>) {
        self.navigate_edge(true, cx);
    }

    /// Moves selection to the last row, mirroring [`Launcher::navigate`]'s
    /// surface guards.
    pub(crate) fn navigate_last(&mut self, cx: &mut Context<Self>) {
        self.navigate_edge(false, cx);
    }

    fn navigate_edge(&mut self, first: bool, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        if self.home.alias_target.is_some()
            || self.presentation() != crate::home::Presentation::Expanded
        {
            return;
        }
        if self.form_open() {
            self.move_placeholder(if first { -10_000 } else { 10_000 }, cx);
            return;
        }
        if let Some(panel) = &mut self.panel {
            let len = panel.visible_entries().len();
            if len > 0 {
                panel.select_index(if first { 0 } else { len - 1 });
            }
            cx.notify();
            return;
        }
        if self.setup.is_some() {
            return;
        }
        if self.clipboard_menu_open() {
            self.clipboard_menu_navigate(if first { -10_000 } else { 10_000 });
            cx.notify();
            return;
        }
        if self.feature_menu_open() {
            self.feature_menu_navigate(if first { -10_000 } else { 10_000 });
            cx.notify();
            return;
        }
        if self.local.mode.is_some() {
            self.feature_navigate(if first { -10_000 } else { 10_000 }, cx);
            cx.notify();
            return;
        }
        if self.emoji_query.is_some() {
            let len = self.emoji_results.len();
            if len > 0 {
                self.emoji_selected = if first { 0 } else { len - 1 };
                self.emoji_scroll
                    .scroll_to_item(self.emoji_selected, ScrollStrategy::Center);
                #[cfg(feature = "upstream-candidate")]
                {
                    self.selection_announcement =
                        self.emoji_results.get(self.emoji_selected).map(|hit| {
                            format!(
                                "{}, emoji {} of {}",
                                hit.accessible_name,
                                self.emoji_selected + 1,
                                len
                            )
                        });
                }
            }
            cx.notify();
            return;
        }
        if self.detail.is_some()
            || matches!(route_query(self.engine.query()), QueryRoute::Calculator(_))
        {
            return;
        }
        if !self.engine.results().is_empty() {
            let index = if first {
                0
            } else {
                self.engine.results().len() - 1
            };
            self.engine.select_index(index);
            self.scroll
                .scroll_to_item(self.results_slot(index), ScrollStrategy::Center);
        }
        #[cfg(feature = "upstream-candidate")]
        self.announce_selection();
        cx.notify();
    }

    /// Publish a result title, 1-based position and set size for the polite
    /// live region. Focus deliberately stays in the query field.
    #[cfg(feature = "upstream-candidate")]
    pub(crate) fn announce_selection(&mut self) {
        let count = self.engine.results().len();
        self.selection_announcement = match self.engine.selected() {
            Some(command) => {
                let position = self.engine.selected_index().unwrap_or(0) + 1;
                Some(format!(
                    "{}, result {} of {}",
                    command.title, position, count
                ))
            }
            None => Some("No results".into()),
        };
    }

    pub(crate) fn close_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panel = None;
        self.engine.close_actions();
        self.action_input
            .update(cx, |input, cx| input.clear(window, cx));
        compat::focus(window, &self.input.focus_handle(cx), cx);
        cx.notify();
    }

    pub(crate) fn toggle_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx)
            || self.detail.is_some()
            || self.setup.is_some()
            || self.home.alias_target.is_some()
        {
            return;
        }
        #[cfg(windows)]
        if self.local.window_config.editor.is_some() {
            return;
        }
        if self.form_open() {
            self.toggle_placeholder_picker(window, cx);
            return;
        }
        if self.emoji_query.is_some() {
            self.status = "Emoji mode: use Up/Down and Enter to copy".into();
            cx.notify();
            return;
        }
        if self.local.mode.is_some() {
            self.toggle_feature_menu(window, cx);
            cx.notify();
            return;
        }
        if let Some(kind) = self
            .local
            .mode
            .as_ref()
            .map(crate::feature_mode::FeatureMode::kind)
        {
            self.status = kind.hint().to_owned();
            cx.notify();
            return;
        }
        if self.panel.is_some() {
            self.close_actions(window, cx);
            return;
        }
        if self.engine.query().trim().is_empty() && self.home_needs_refresh() {
            self.resync_search();
        }
        self.refresh_home();
        let entry = |id, title: &str, shortcut: Option<&str>| ActionEntry {
            id,
            title: title.into(),
            shortcut: shortcut.map(str::to_owned),
        };
        let token = self.engine.query_token();
        let (target, entries) = match route_query(self.engine.query()) {
            QueryRoute::Calculator(Ok(_)) => (
                PanelTarget::Calculator {
                    expression: self.engine.query().into(),
                    token,
                },
                vec![
                    entry(ActionId::Primary, "Copy result", Some("Enter")),
                    entry(
                        ActionId::CopyTarget,
                        "Copy expression",
                        Some("Ctrl+Shift+C"),
                    ),
                ],
            ),
            QueryRoute::Calculator(Err(_)) => return,
            QueryRoute::Search => {
                let Some(command) = self.engine.selected() else {
                    return;
                };
                let mut entries = Vec::new();
                if let Some(primary) = result_presentation::command(command).primary {
                    entries.push(entry(ActionId::Primary, primary, Some("Enter")));
                }
                if command.id.namespace() == "launcher-run" {
                    entries.push(entry(ActionId::CancelRun, "Cancel Script", None));
                } else if let Some(copy) = result_presentation::copy_action(command) {
                    entries.push(entry(ActionId::CopyTarget, copy, Some("Ctrl+Shift+C")));
                }
                if self.can_favorite(command) {
                    let pinned = self.engine.signals().is_favorite(&command.id);
                    entries.push(entry(
                        ActionId::ToggleFavorite,
                        if pinned {
                            "Remove from Favorites"
                        } else {
                            "Add to Favorites"
                        },
                        None,
                    ));
                    let (previous, next) = self.favorite_neighbors(&command.id);
                    if previous.is_some() {
                        entries.push(entry(ActionId::MoveFavoriteUp, "Move Favorite Up", None));
                    }
                    if next.is_some() {
                        entries.push(entry(
                            ActionId::MoveFavoriteDown,
                            "Move Favorite Down",
                            None,
                        ));
                    }
                    if command.id.namespace() != "window" {
                        entries.push(entry(ActionId::AssignAlias, "Assign Alias", None));
                    }
                    if crate::item_hotkeys::supports(command) {
                        entries.push(entry(ActionId::AssignHotkey, "Assign Hotkey", None));
                    }
                    if self.has_learned_ranking(&command.id) {
                        entries.push(entry(ActionId::ResetRanking, "Reset Ranking", None));
                    }
                }
                if command.search_role == ansa_domain::SearchRole::Script {
                    entries.push(entry(ActionId::EditScript, "Edit Script", None));
                }
                #[cfg(windows)]
                if command.id.namespace() == "window" {
                    let id = command.id.local();
                    let settings = &self.local.window_config.settings;
                    if settings.operation(id).is_some() || settings.layouts.contains_key(id) {
                        entries.push(entry(
                            ActionId::ConfigureWindowCommand,
                            "Assign Alias or Hotkey",
                            None,
                        ));
                    }
                    if settings.presets.contains_key(id)
                        || matches!(
                            settings.operation(id),
                            Some(ansa_platform_api::window::management::Operation::Tile(_))
                        )
                    {
                        entries.push(entry(
                            ActionId::DuplicateWindowCommand,
                            "Duplicate as Custom Command",
                            None,
                        ));
                    }
                    entries.push(entry(
                        ActionId::WindowManagementSettings,
                        "Window Management Settings",
                        None,
                    ));
                }
                (
                    PanelTarget::Command {
                        id: command.id.clone(),
                        token,
                    },
                    entries,
                )
            }
        };
        self.action_input
            .update(cx, |input, cx| input.clear(window, cx));
        self.panel = Some(ActionPanel::open(target, entries));
        compat::focus(window, &self.action_input.focus_handle(cx), cx);
        self.home.strip_focus = None;
        cx.notify();
    }

    pub(crate) fn execute_panel(
        &mut self,
        clicked: Option<ActionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing(cx) {
            return;
        }
        let Some(panel) = self.panel.as_ref() else {
            return;
        };
        if !panel.target().is_current(&self.engine) {
            self.status = "Action target changed — reopen actions".into();
            self.close_actions(window, cx);
            return;
        }
        let Some(action) = clicked.or_else(|| panel.selected().map(|entry| entry.id)) else {
            return;
        };
        if !panel
            .visible_entries()
            .iter()
            .any(|entry| entry.id == action)
        {
            return;
        }
        self.close_actions(window, cx);
        match action {
            ActionId::Primary => self.execute_primary(window, cx),
            ActionId::ConfigureWindowCommand
            | ActionId::DuplicateWindowCommand
            | ActionId::WindowManagementSettings => {
                #[cfg(windows)]
                if let Some(id) = self
                    .engine
                    .selected()
                    .map(|command| command.id.local().to_owned())
                {
                    match action {
                        ActionId::ConfigureWindowCommand => {
                            self.configure_window_command(id, window, cx)
                        }
                        ActionId::DuplicateWindowCommand => {
                            self.duplicate_window_command(&id, window, cx)
                        }
                        ActionId::WindowManagementSettings => self.open_window_editor(
                            crate::window_editor::EditorKind::Settings,
                            window,
                            cx,
                        ),
                        _ => unreachable!(),
                    }
                }
            }
            ActionId::CopyTarget => self.copy_target(window, cx),
            ActionId::CancelRun => self.cancel_active_script(cx),
            ActionId::EditScript => {
                if let Some(id) = self
                    .engine
                    .selected()
                    .map(|command| command.id.local().to_owned())
                {
                    self.edit_root_script(&id, window, cx);
                }
            }
            ActionId::ToggleFavorite
            | ActionId::MoveFavoriteUp
            | ActionId::MoveFavoriteDown
            | ActionId::AssignAlias
            | ActionId::AssignHotkey
            | ActionId::ResetRanking => {
                if let Some(id) = self
                    .engine
                    .selected()
                    .filter(|command| self.can_favorite(command))
                    .map(|command| command.id.clone())
                {
                    match action {
                        ActionId::ToggleFavorite => self.change_favorite(&id, 0, cx),
                        ActionId::MoveFavoriteUp => self.change_favorite(&id, -1, cx),
                        ActionId::MoveFavoriteDown => self.change_favorite(&id, 1, cx),
                        ActionId::AssignAlias => self.open_alias(id, window, cx),
                        ActionId::AssignHotkey => self.open_item_editor(id, true, window, cx),
                        ActionId::ResetRanking => self.reset_ranking(Some(&id), cx),
                        _ => unreachable!(),
                    }
                }
            }
        }
    }

    pub(crate) fn tab_focus(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        if self.home.alias_target.is_some() || self.compact_tab(forward, window, cx) {
            return;
        }
        #[cfg(windows)]
        if self.window_editor_tab(forward, window, cx) {
            return;
        }
        if self.form_open() {
            if self.move_placeholder(if forward { 1 } else { -1 }, cx) {
                return;
            }
            self.form_move_focus(forward, window, cx);
            return;
        }
        if self.feature_menu_open() {
            self.feature_menu_navigate(if forward { 1 } else { -1 });
            cx.notify();
            return;
        }
        if self.feature_search_input() == &self.collection_input {
            self.toggle_actions(window, cx);
            return;
        }
        if self.setup.is_some() {
            self.setup_move_focus(forward, window, cx);
            return;
        }
        if self.panel.is_some() {
            self.close_actions(window, cx);
            compat::focus(window, &self.actions_focus, cx);
        } else if self.actions_focus.is_focused(window) {
            compat::focus(window, &self.input.focus_handle(cx), cx);
        } else {
            compat::focus(window, &self.actions_focus, cx);
        }
        cx.notify();
    }

    /// Handles Escape with the same precedence as the action panel: close the
    /// menu, then setup, then details, and finally dismiss the launcher.
    pub(crate) fn on_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "linux")]
        eprintln!(
            "DBG3 escape q={:?} menu={} mode={} panel={} detail={} setup={} strip={} title={} input_focus={} coll_focus={} action_focus={} block={}",
            self.engine.query(),
            self.local.window_menu.is_some(),
            self.local.mode.is_some(),
            self.panel.is_some(),
            self.detail.is_some(),
            self.setup.is_some(),
            self.home.strip_focus.is_some(),
            self.window_settings_title_typing,
            self.input.focus_handle(cx).is_focused(window),
            self.collection_input.focus_handle(cx).is_focused(window),
            self.action_input.focus_handle(cx).is_focused(window),
            self.dismissal_blocked(cx),
        );
        if self.is_composing(cx) {
            return;
        }
        if self.home.alias_target.is_some() {
            self.close_alias(window, cx);
            return;
        }
        if self.home.strip_focus.take().is_some() {
            cx.notify();
            return;
        }
        #[cfg(windows)]
        if self.close_window_editor(window, cx) {
            return;
        }
        if self.panel.is_some() {
            self.close_actions(window, cx);
        } else if self
            .local
            .form
            .as_ref()
            .is_some_and(|form| form.placeholder.is_some())
        {
            self.toggle_placeholder_picker(window, cx);
        } else if self.form_open() {
            self.cancel_collection_editor(window, cx);
        } else if self.close_feature_overlays(window, cx) || self.close_clipboard_overlays() {
            // A root-level overlay (for example X11 window settings) returns
            // to empty Root Search. Inside a feature view, keep its query.
            if self.local.mode.is_none() && !self.feature_menu_open() {
                self.input.update(cx, |input, cx| input.clear(window, cx));
                // The text field emits Changed as a deferred effect. Apply the
                // empty query now as well so a second Escape in the same event
                // burst sees the root state and dismisses the launcher.
                self.on_input_changed("", window, cx);
            }
            self.focus_feature_search(window, cx);
            window.activate_window();
            #[cfg(target_os = "linux")]
            eprintln!(
                "DBG3 closed overlay q={:?} input_focus={}",
                self.engine.query(),
                self.input.focus_handle(cx).is_focused(window)
            );
        } else if self.local.mode.is_some() {
            self.input.update(cx, |input, cx| input.clear(window, cx));
            compat::focus(window, &self.input.focus_handle(cx), cx);
        } else if self.setup.is_some() {
            self.setup_activate_control(daily::SetupControl::Close, window, cx);
        } else if self.detail.take().is_some() {
            self.input.update(cx, |input, cx| input.clear(window, cx));
            compat::focus(window, &self.input.focus_handle(cx), cx);
        } else if !self.engine.query().is_empty() {
            self.input.update(cx, |input, cx| input.clear(window, cx));
            compat::focus(window, &self.input.focus_handle(cx), cx);
        } else {
            #[cfg(target_os = "linux")]
            eprintln!("DBG3 dismissing");
            self.dismiss(true, window, cx);
        }
        cx.notify();
    }
}
