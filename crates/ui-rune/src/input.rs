//! Keyboard routing for the launcher window.

use ansa_core::action_panel::{ActionEntry, ActionId, ActionPanel, PanelTarget};
use ansa_core::query::{QueryRoute, route_query};
use ansa_domain::CommandId;
use ansa_platform_api::window::WindowAction;
use rune::{Key, KeyEvent, Tx};

use crate::Launcher;
use crate::app::DeeplinkConfirmFocus;
use crate::features::FeatureKind;
use crate::home::favoriteable;

pub(crate) fn on_key(s: &mut Launcher, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let handled = key_capture(s, ev, tx);
    if handled {
        s.process_pending_deeplinks(tx);
    }
    handled
}

pub(crate) fn on_open_url(s: &mut Launcher, url: &str, tx: &mut Tx) {
    s.on_open_url(url, tx);
}

fn key_text_char(key: &Key) -> Option<char> {
    match key {
        Key::Text(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(ch), None) => Some(ch),
                _ => None,
            }
        }
        Key::Command(ch) => Some(*ch),
        _ => None,
    }
}

pub(crate) fn key_capture(s: &mut Launcher, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // External command-link confirmation is modal over every surface. Cancel
    // is focused by default so an incidental Enter never runs the command.
    if s.deeplink_confirm.is_some() {
        let runnable = s
            .deeplink_confirm
            .as_ref()
            .is_some_and(|confirm| confirm.runnable);
        match &ev.key {
            Key::Escape => s.cancel_deeplink_confirm(tx),
            Key::Enter => s.activate_deeplink_confirm(tx),
            Key::Text(text) if text == " " => s.activate_deeplink_confirm(tx),
            Key::Tab if runnable => s.toggle_deeplink_confirm_focus(),
            Key::Left | Key::Up => s.set_deeplink_confirm_focus(DeeplinkConfirmFocus::Cancel),
            Key::Right | Key::Down if runnable => {
                s.set_deeplink_confirm_focus(DeeplinkConfirmFocus::Run)
            }
            _ => {}
        }
        return true;
    }

    // First-run setup card is modal over the launcher.
    if s.setup.is_some() {
        if s.setup_shortcut_recording() {
            if s.setup_record_key(ev) {
                return true;
            }
        } else {
            match &ev.key {
                Key::Escape => {
                    s.setup_back(tx);
                }
                Key::Down | Key::Tab => s.setup_focus_next(true),
                Key::Up => s.setup_focus_next(false),
                Key::Enter => s.setup_activated_focused(tx),
                Key::Text(text) if text == " " => s.setup_activated_focused(tx),
                Key::Backspace => {
                    s.setup_back(tx);
                }
                _ => {}
            }
        }
        return true;
    }

    // Inline clipboard text editor.
    if s.local.clipboard_edit.is_some() {
        match &ev.key {
            Key::Escape => {
                s.local.clipboard_edit = None;
                return true;
            }
            Key::Enter if !ev.mods.shift => {
                s.save_clipboard_editor();
                return true;
            }
            _ => return false,
        }
    }

    // Alias editor overlay.
    if s.home.alias_target.is_some() {
        match &ev.key {
            Key::Escape => {
                s.home.alias_target = None;
                s.alias_edit = rune::TextEdit::new("");
                return true;
            }
            Key::Enter => {
                s.save_alias();
                return true;
            }
            _ => return false,
        }
    }

    // Window management editor overlay.
    if s.window.editor.is_some() {
        if s.window_record_key(ev, tx) {
            return true;
        }
        let ctrl = ev.mods.ctrl || ev.mods.cmd;
        if ctrl
            && (key_text_char(&ev.key).is_some_and(|ch| ch.eq_ignore_ascii_case(&'s'))
                || ev.key == Key::Enter)
        {
            s.save_window_editor(tx);
            return true;
        }
        match &ev.key {
            Key::Escape => {
                s.close_window_editor(tx);
                return true;
            }
            Key::Tab => {
                s.window_editor_tab(!ev.mods.shift, tx);
                return true;
            }
            Key::Down => {
                s.window_editor_tab(true, tx);
                return true;
            }
            Key::Up => {
                s.window_editor_tab(false, tx);
                return true;
            }
            _ => return false,
        }
    }

    // Collection form: text fields own typing; navigation/shortcuts stay here.
    if s.local.form.is_some() {
        let ctrl = ev.mods.ctrl || ev.mods.cmd;
        if ctrl && key_text_char(&ev.key).is_some_and(|ch| ch.eq_ignore_ascii_case(&'s')) {
            s.save_form();
            return true;
        }
        if ev.key == Key::Enter && ctrl {
            s.save_form();
            return true;
        }
        match &ev.key {
            Key::Escape => {
                s.close_form();
                tx.focus("search", false);
                return true;
            }
            Key::Tab => {
                s.form_move_focus(!ev.mods.shift, tx);
                return true;
            }
            Key::Down => {
                s.form_move_focus(true, tx);
                return true;
            }
            Key::Up => {
                s.form_move_focus(false, tx);
                return true;
            }
            _ => return false,
        }
    }

    // Quick Look overlay.
    if s.local.quick_look.is_some() {
        match &ev.key {
            Key::Escape | Key::Enter => {
                s.close_quick_look();
            }
            Key::Text(text) if text == " " => {
                if !s.quick_look_toggle_playback() {
                    s.close_quick_look();
                }
            }
            _ => {
                s.close_quick_look();
            }
        }
        return true;
    }

    // Quick AI message box.
    if s.ai.quick.open && crate::ai::quick_ai_key(s, ev, tx) {
        return true;
    }

    // Global combos.
    if s.panel.is_some() && execute_action_shortcut(s, ev, tx) {
        return true;
    }
    let ctrl = ev.mods.ctrl || ev.mods.cmd;
    if ctrl {
        if let Some(lower) = key_text_char(&ev.key).map(|ch| ch.to_ascii_lowercase()) {
            if lower == ',' && !ev.mods.shift {
                s.show_settings(tx);
                return true;
            }
            if lower == 'q' && !ev.mods.shift {
                s.leave_camera_on_hide();
                tx.quit();
                return true;
            }
            if lower == 'k' && !ev.mods.shift {
                toggle_actions(s, tx);
                return true;
            }
            if lower == 't' && ev.mods.shift {
                s.toggle_theme();
                s.status = format!("Theme: {}", if s.light { "Light" } else { "Dark" });
                return true;
            }
            if lower == 'g' && ev.mods.shift {
                s.toggle_glass();
                s.status = format!("Backdrop: {}", if s.glass { "Glass" } else { "Solid" });
                return true;
            }
            if lower == 'h' && ev.mods.shift {
                let next = if s.home.preferences.window_mode == ansa_storage::WindowMode::Expanded {
                    ansa_storage::WindowMode::Compact
                } else {
                    ansa_storage::WindowMode::Expanded
                };
                s.home.preferences.window_mode = next;
                s.status = format!("Window: {next:?}");
                s.sync_window_height(tx);
                return true;
            }
            if lower == 'n' && !ev.mods.shift {
                navigate(s, 1, tx);
                return true;
            }
            if lower == 'p' && !ev.mods.shift {
                if s.active_feature_kind() == Some(FeatureKind::Clipboard) {
                    s.cycle_clipboard_type_filter();
                } else {
                    navigate(s, -1, tx);
                }
                return true;
            }
            if lower == 'c' && ev.mods.shift && s.panel.is_none() {
                copy_target(s);
                return true;
            }
        }
        match &ev.key {
            Key::Home => {
                navigate_edge(s, true, tx);
                return true;
            }
            Key::End => {
                navigate_edge(s, false, tx);
                return true;
            }
            _ => {}
        }
    }

    // Action panel.
    if s.panel.is_some() {
        match &ev.key {
            Key::Escape => {
                s.panel = None;
                focus_feature_or_search(s, tx);
                return true;
            }
            Key::Down => {
                navigate(s, 1, tx);
                return true;
            }
            Key::Up => {
                navigate(s, -1, tx);
                return true;
            }
            Key::PageDown => {
                navigate(s, ansa_core::DEFAULT_PAGE_SIZE as i32, tx);
                return true;
            }
            Key::PageUp => {
                navigate(s, -(ansa_core::DEFAULT_PAGE_SIZE as i32), tx);
                return true;
            }
            Key::Enter if !ctrl && !ev.mods.alt && !ev.mods.shift => {
                execute_panel_action(s, tx);
                return true;
            }
            _ => return false,
        }
    }

    // Emoji browser.
    if s.emoji_query.is_some() {
        match &ev.key {
            Key::Escape => {
                s.query = rune::TextEdit::new("");
                s.emoji_query = None;
                s.emoji_results.clear();
                s.engine.set_query("");
                s.status = "Ready".to_owned();
                tx.focus("search", false);
                return true;
            }
            Key::Right | Key::Down => {
                if !s.emoji_results.is_empty() {
                    s.emoji_selected = (s.emoji_selected + 1) % s.emoji_results.len();
                }
                return true;
            }
            Key::Left | Key::Up => {
                if !s.emoji_results.is_empty() {
                    s.emoji_selected =
                        (s.emoji_selected + s.emoji_results.len() - 1) % s.emoji_results.len();
                }
                return true;
            }
            Key::Enter => {
                if let Some(hit) = s.emoji_results.get(s.emoji_selected).cloned() {
                    match s.copy_text(&hit.grapheme) {
                        Ok(()) => {
                            s.status = format!("Copied {} {}", hit.grapheme, hit.name);
                            s.dismiss(true);
                        }
                        Err(error) => s.status = format!("Copy failed: {error}"),
                    }
                }
                return true;
            }
            _ => return false,
        }
    }

    // Feature surfaces.
    if s.local.mode.is_some() {
        if s.active_feature_kind() == Some(FeatureKind::Camera) && s.panel.is_none() {
            let ctrl = ev.mods.ctrl || ev.mods.cmd;
            if ctrl && key_text_char(&ev.key).is_some_and(|ch| ch.eq_ignore_ascii_case(&'m')) {
                s.camera_toggle_mirror();
                return true;
            }
            match &ev.key {
                Key::Tab => {
                    s.camera_cycle(if ev.mods.shift { -1 } else { 1 });
                    return true;
                }
                Key::Down => {
                    s.camera_cycle(1);
                    return true;
                }
                Key::Up => {
                    s.camera_cycle(-1);
                    return true;
                }
                Key::Text(text) if !ctrl && !ev.mods.alt && text.eq_ignore_ascii_case("m") => {
                    s.camera_toggle_mirror();
                    return true;
                }
                Key::Text(text)
                    if !ctrl
                        && !ev.mods.alt
                        && text.eq_ignore_ascii_case("r")
                        && s.camera_can_retry() =>
                {
                    s.camera_retry();
                    return true;
                }
                _ => {}
            }
        }
        if s.active_feature_kind() == Some(FeatureKind::Clipboard) {
            let ctrl = ev.mods.ctrl || ev.mods.cmd;
            if ctrl && !ev.mods.alt && !ev.mods.shift {
                let digit = match &ev.key {
                    Key::Text(text) if text.len() == 1 => text.as_bytes()[0]
                        .is_ascii_digit()
                        .then_some(text.as_bytes()[0]),
                    Key::Command(ch) if (*ch as u32) >= 48 && (*ch as u32) <= 57 => Some(*ch as u8),
                    _ => None,
                };
                if let Some(digit) = digit {
                    let index = match digit {
                        b'1'..=b'9' => usize::from(digit - b'1'),
                        b'0' => 9,
                        _ => 0,
                    };
                    s.quick_paste_pinned(index, tx);
                    return true;
                }
            }
            if ev.mods.alt && !ctrl && matches!(&ev.key, Key::Up | Key::Down) {
                let pinned = matches!(
                    s.local.mode.as_ref(),
                    Some(crate::features::FeatureMode::Clipboard(mode))
                        if mode.selected().is_some_and(|row| row.pinned)
                );
                if pinned && let Some(id) = s.selected_clipboard_id() {
                    let delta = if ev.key == Key::Up { -1 } else { 1 };
                    s.move_clipboard_pin(id, delta);
                    return true;
                }
            }
            if !ctrl
                && !ev.mods.alt
                && matches!(&ev.key, Key::Text(text) if text == " ")
                && s.feature_edit.text.trim().is_empty()
            {
                s.open_quick_look();
                return true;
            }
        }
        let login_prompt = matches!(
            s.local.mode.as_ref(),
            Some(crate::features::FeatureMode::Extensions(mode)) if mode.login_prompt
        );
        if login_prompt {
            match &ev.key {
                Key::Escape => {
                    s.dismiss_spotify_login_prompt();
                    return true;
                }
                Key::Enter => {
                    s.accept_spotify_login_prompt();
                    return true;
                }
                Key::Down | Key::Up | Key::PageDown | Key::PageUp => return true,
                _ => {}
            }
        }
        match &ev.key {
            Key::Escape => {
                if s.active_feature_kind() == Some(FeatureKind::Camera) {
                    s.close_camera(tx);
                    return true;
                }
                if matches!(
                    s.local.mode.as_ref(),
                    Some(crate::features::FeatureMode::Extensions(mode)) if mode.store.is_some()
                ) {
                    s.close_extension_store();
                    return true;
                }
                if matches!(
                    s.local.mode.as_ref(),
                    Some(crate::features::FeatureMode::Extensions(mode)) if mode.filter_open
                ) {
                    s.close_extension_filter();
                    return true;
                }
                s.leave_feature(tx);
                return true;
            }
            Key::Down => {
                s.feature_navigate(1);
                return true;
            }
            Key::Up => {
                s.feature_navigate(-1);
                return true;
            }
            Key::PageDown => {
                for _ in 0..8 {
                    s.feature_navigate(1);
                }
                return true;
            }
            Key::PageUp => {
                for _ in 0..8 {
                    s.feature_navigate(-1);
                }
                return true;
            }
            Key::Enter => {
                let alternate = ev.mods.ctrl || ev.mods.cmd;
                match s.active_feature_kind() {
                    Some(FeatureKind::Clipboard) if alternate => s.activate_clipboard_secondary(tx),
                    Some(FeatureKind::Clipboard) => s.activate_clipboard(tx),
                    Some(FeatureKind::Snippets) => s.activate_snippets(tx),
                    Some(FeatureKind::Scripts) => s.activate_scripts(tx),
                    Some(FeatureKind::Windows) => s.activate_window_row(tx),
                    Some(FeatureKind::Extensions) => s.activate_extension(tx),
                    Some(FeatureKind::Camera) => s.camera_take_photo(tx),
                    None => {}
                }
                return true;
            }
            _ => return false,
        }
    }

    // Detail overlay (About, etc).
    if s.detail.is_some() {
        match &ev.key {
            Key::Escape | Key::Enter => {
                s.detail = None;
                return true;
            }
            _ => return false,
        }
    }

    // Root navigation.
    match &ev.key {
        Key::Escape => {
            if !s.query.text.is_empty() {
                s.query = rune::TextEdit::new("");
                s.query.focused = true;
                s.on_query_changed(tx);
                tx.focus("search", false);
            } else {
                s.dismiss(true);
            }
            true
        }
        Key::Tab
            if s.ai.config.enabled
                && !ev.mods.shift
                && !ev.mods.ctrl
                && !ev.mods.alt
                && !ev.mods.cmd
                && !ev.mods.logo =>
        {
            s.open_quick_ai("", tx);
            true
        }
        Key::Down => {
            navigate(s, 1, tx);
            true
        }
        Key::Up => {
            navigate(s, -1, tx);
            true
        }
        Key::PageDown => {
            if s.query.text.is_empty() {
                for _ in 0..8 {
                    navigate(s, 1, tx);
                }
            } else {
                s.engine.page_down();
                s.home_selected = 0;
            }
            true
        }
        Key::PageUp => {
            if s.query.text.is_empty() {
                for _ in 0..8 {
                    navigate(s, -1, tx);
                }
            } else {
                s.engine.page_up();
            }
            true
        }
        Key::Home if ev.mods.alt || ev.mods.ctrl || ev.mods.cmd => {
            navigate_edge(s, true, tx);
            true
        }
        Key::End if ev.mods.alt || ev.mods.ctrl || ev.mods.cmd => {
            navigate_edge(s, false, tx);
            true
        }
        Key::Enter => {
            activate(s, tx);
            true
        }
        _ => false,
    }
}

fn reveal_feature_selection(s: &Launcher, tx: &mut Tx) {
    let key = match s.local.mode.as_ref() {
        Some(crate::features::FeatureMode::Clipboard(mode)) => {
            mode.selected().map(|row| format!("clip-row-{}", row.id))
        }
        Some(crate::features::FeatureMode::Snippets(mode)) => {
            Some(format!("snippet-row-{}", mode.selected()))
        }
        Some(crate::features::FeatureMode::Scripts(mode)) => mode
            .selected_index()
            .map(|index| format!("script-row-{index}")),
        Some(crate::features::FeatureMode::Windows(mode)) => mode
            .selected()
            .map(|row| format!("window-row-{}-{}", row.id, mode.selected_index())),
        Some(crate::features::FeatureMode::Extensions(mode)) => match &mode.view {
            crate::extensions::ExtensionView::Manager if mode.store.is_some() => {
                Some(format!("extension-store-row-{}", mode.selected))
            }
            crate::extensions::ExtensionView::Manager => {
                Some(format!("extension-row-{}", mode.selected))
            }
            crate::extensions::ExtensionView::Detail { .. } => {
                Some(format!("extension-result-{}", mode.selected))
            }
        },
        Some(crate::features::FeatureMode::Camera(_)) => None,
        None => None,
    };
    if let Some(key) = key {
        tx.scroll_into_view_in("list", key);
    }
}

fn navigate(s: &mut Launcher, delta: i32, tx: &mut Tx) {
    if let Some(panel) = s.panel.as_mut() {
        panel.move_selection(delta);
        if let Some(index) = panel.selected_index() {
            tx.scroll_into_view_in("action-list", format!("action-{index}"));
        }
        return;
    }
    if s.active_feature_kind().is_some() {
        s.feature_navigate(delta);
        reveal_feature_selection(s, tx);
        return;
    }
    if s.emoji_query.is_some() {
        return;
    }
    if s.query.text.trim().is_empty() {
        let len = s.home_model_len();
        if len == 0 {
            s.home_selected = 0;
            return;
        }
        let current = s.home_selected.min(len - 1) as i64;
        s.home_selected = (current + i64::from(delta)).rem_euclid(len as i64) as usize;
        tx.scroll_into_view_in("list", format!("home-row-{}", s.home_selected));
        return;
    }
    if matches!(route_query(&s.query.text), QueryRoute::Search) {
        let count = s
            .engine
            .results()
            .len()
            .min(crate::views::launcher::MAX_SEARCH_RESULTS);
        if count == 0 {
            return;
        }
        let current = s.engine.selected_index().unwrap_or(0).min(count - 1) as i64;
        let next = (current + i64::from(delta)).clamp(0, count as i64 - 1) as usize;
        s.engine.select_index(next);
        tx.scroll_into_view_in("list", format!("result-{next}"));
    }
}

fn navigate_edge(s: &mut Launcher, first: bool, tx: &mut Tx) {
    if let Some(panel) = s.panel.as_mut() {
        let count = panel.visible_entries().len();
        if count > 0 {
            panel.select_index(if first { 0 } else { count - 1 });
            if let Some(index) = panel.selected_index() {
                tx.scroll_into_view_in("action-list", format!("action-{index}"));
            }
        }
        return;
    }
    if let Some(mode) = s.local.mode.as_mut() {
        let len = mode.row_count();
        if len > 0 {
            mode.select_index(if first { 0 } else { len - 1 });
            if s.active_feature_kind() == Some(FeatureKind::Clipboard) {
                s.load_clipboard_preview();
            }
            reveal_feature_selection(s, tx);
        }
        return;
    }
    if s.query.text.trim().is_empty() {
        let len = s.home_model_len();
        if len > 0 {
            s.home_selected = if first { 0 } else { len - 1 };
            tx.scroll_into_view_in("list", format!("home-row-{}", s.home_selected));
        }
        return;
    }
    let count = s
        .engine
        .results()
        .len()
        .min(crate::views::launcher::MAX_SEARCH_RESULTS);
    if count > 0 {
        let index = if first { 0 } else { count - 1 };
        s.engine.select_index(index);
        tx.scroll_into_view_in("list", format!("result-{index}"));
    }
}

pub(crate) fn activate(s: &mut Launcher, tx: &mut Tx) {
    if s.panel.is_some() {
        execute_panel_action(s, tx);
        return;
    }
    if s.detail.is_some() {
        s.detail = None;
        return;
    }
    if s.active_feature_kind().is_some() {
        match s.active_feature_kind() {
            Some(FeatureKind::Clipboard) => s.activate_clipboard(tx),
            Some(FeatureKind::Snippets) => s.activate_snippets(tx),
            Some(FeatureKind::Scripts) => s.activate_scripts(tx),
            Some(FeatureKind::Windows) => s.activate_window_row(tx),
            Some(FeatureKind::Extensions) => s.activate_extension(tx),
            Some(FeatureKind::Camera) => s.camera_take_photo(tx),
            None => {}
        }
        return;
    }
    let query = s.query.text.clone();
    if query.trim().is_empty() {
        let command = s.home.model.rows.get(s.home_selected).cloned();
        if let Some(command) = command {
            s.execute_root_command(&command, tx);
        }
        return;
    }
    if let QueryRoute::Calculator(result) = route_query(&query) {
        match result {
            Ok(value) => {
                let formatted = value.format();
                match s.copy_text(&formatted) {
                    Ok(()) => {
                        s.status = format!("Copied {formatted}");
                        if let Ok(id) = CommandId::new("calculator:result") {
                            s.record_use(&id);
                        }
                    }
                    Err(error) => s.status = format!("Copy failed: {error}"),
                }
            }
            Err(error) => s.status = format!("Calculator: {error}"),
        }
        return;
    }
    if let Some(command) = s.engine.selected().cloned() {
        s.execute_root_command(&command, tx);
    }
}

fn copy_target(s: &mut Launcher) {
    let query = s.query.text.clone();
    if let QueryRoute::Calculator(Ok(value)) = route_query(&query) {
        let formatted = value.format();
        match s.copy_text(&formatted) {
            Ok(()) => s.status = format!("Copied {formatted}"),
            Err(error) => s.status = format!("Copy failed: {error}"),
        }
        return;
    }
    let command = if s.query.text.trim().is_empty() {
        s.home.model.rows.get(s.home_selected).cloned()
    } else {
        s.engine.selected().cloned()
    };
    let Some(command) = command else {
        return;
    };
    let text = match &command.kind {
        ansa_domain::CommandKind::Application { path } => path.clone(),
        ansa_domain::CommandKind::Quicklink { url } => url.clone(),
        _ => command.title.clone(),
    };
    match s.copy_text(&text) {
        Ok(()) => s.status = format!("Copied {}", command.title),
        Err(error) => s.status = format!("Copy failed: {error}"),
    }
}

fn feature_action_entries(s: &Launcher) -> Option<(PanelTarget, Vec<ActionEntry>)> {
    let kind = s.active_feature_kind()?;
    let token = s.engine.query_token();
    let synthetic = CommandId::new("ansa:actions").expect("valid actions target");
    let mut target_id = synthetic;
    let mut entries = Vec::new();
    match kind {
        FeatureKind::Clipboard => {
            let mode = match s.local.mode.as_ref()? {
                crate::features::FeatureMode::Clipboard(mode) => mode,
                _ => return None,
            };
            if let Some(row) = mode.selected().cloned() {
                target_id = CommandId::new(format!("clipboard-item:{}", row.id)).ok()?;
                entries.push(ActionEntry::new(
                    ActionId::Primary,
                    match s.local.clipboard_settings.default_action {
                        ansa_storage::ClipboardActivationAction::Paste => "Paste",
                        ansa_storage::ClipboardActivationAction::Copy => "Copy",
                        ansa_storage::ClipboardActivationAction::PlainText => "Paste as Plain Text",
                    },
                ));
                entries.push(ActionEntry::new(ActionId::CopyTarget, "Copy"));
                entries.push(ActionEntry::new(
                    ActionId::PasteClipboardKeepOpen,
                    "Paste and Keep Window Open",
                ));
                entries.push(ActionEntry::new(
                    ActionId::PasteClipboardPlainText,
                    "Paste as Plain Text",
                ));
                entries.push(ActionEntry::new(
                    ActionId::CopyClipboardPlainText,
                    "Copy as Plain Text",
                ));
                if matches!(
                    row.kind,
                    crate::views::clipboard::ClipboardKind::Image
                        | crate::views::clipboard::ClipboardKind::Files
                ) {
                    entries.push(ActionEntry::new(ActionId::CopyClipboardText, "Copy Text"));
                }
                if row.kind == crate::views::clipboard::ClipboardKind::Files {
                    entries.push(ActionEntry::new(ActionId::CopyClipboardPath, "Copy Path"));
                    entries.push(ActionEntry::new(ActionId::OpenClipboardFile, "Open"));
                    entries.push(ActionEntry::new(
                        ActionId::ShowClipboardFile,
                        "Show in Folder",
                    ));
                } else if row.kind != crate::views::clipboard::ClipboardKind::Image {
                    entries.push(ActionEntry::new(ActionId::EditClipboard, "Edit"));
                }
                entries.push(ActionEntry::new(
                    ActionId::ToggleClipboardPin,
                    if row.pinned { "Unpin" } else { "Pin" },
                ));
                if row.pinned {
                    entries.push(
                        ActionEntry::new(ActionId::MoveClipboardPinUp, "Move Pin Up")
                            .with_shortcut("Alt+Up"),
                    );
                    entries.push(
                        ActionEntry::new(ActionId::MoveClipboardPinDown, "Move Pin Down")
                            .with_shortcut("Alt+Down"),
                    );
                }
                entries.push(ActionEntry::new(ActionId::DeleteClipboard, "Delete"));
                entries.push(
                    ActionEntry::new(ActionId::QuickLookClipboard, "Quick Look")
                        .with_shortcut("Space"),
                );
            }
            entries.push(ActionEntry::new(
                ActionId::ClearClipboardHistory,
                "Clear History",
            ));
            entries.push(ActionEntry::new(ActionId::DeleteAllClipboard, "Delete All"));
            entries.push(
                ActionEntry::new(ActionId::CycleClipboardFilter, "Change Clipboard Type")
                    .with_shortcut("Ctrl+P"),
            );
        }
        FeatureKind::Snippets => {
            let mode = match s.local.mode.as_ref()? {
                crate::features::FeatureMode::Snippets(mode) => mode,
                _ => return None,
            };
            if let Some(row) = mode.rows().get(mode.selected()) {
                target_id = CommandId::from_parts("snippet", &row.id).ok()?;
                entries.push(ActionEntry::new(ActionId::Primary, "Insert"));
                entries.push(ActionEntry::new(ActionId::CopyTarget, "Copy"));
                entries.push(ActionEntry::new(ActionId::EditSnippet, "Edit"));
                entries.push(ActionEntry::new(ActionId::DuplicateSnippet, "Duplicate"));
                entries.push(ActionEntry::new(ActionId::DeleteSnippet, "Delete"));
            }
            entries.push(ActionEntry::new(ActionId::CreateSnippet, "New Snippet"));
        }
        FeatureKind::Scripts => {
            let mode = match s.local.mode.as_ref()? {
                crate::features::FeatureMode::Scripts(mode) => mode,
                _ => return None,
            };
            if let Some(row) = mode.selected_row() {
                target_id = CommandId::from_parts("script", &row.id).ok()?;
                entries.push(ActionEntry::new(
                    ActionId::Primary,
                    if row.running { "Cancel" } else { "Run" },
                ));
                entries.push(ActionEntry::new(ActionId::EditScript, "Edit Script"));
                entries.push(ActionEntry::new(ActionId::DuplicateScript, "Duplicate"));
                entries.push(ActionEntry::new(ActionId::DeleteScript, "Delete"));
            }
            entries.push(ActionEntry::new(ActionId::CreateScript, "New Script"));
        }
        FeatureKind::Windows => {
            let mode = match s.local.mode.as_ref()? {
                crate::features::FeatureMode::Windows(mode) => mode,
                _ => return None,
            };
            let row = mode.selected()?.clone();
            if row.command_id.is_none() && row.operation.is_none() {
                target_id = CommandId::new(format!("window-item:{}-{}", row.pid, row.id)).ok()?;
                entries.push(ActionEntry::new(ActionId::Primary, "Focus Window"));
                for (index, action) in WindowAction::ALL.iter().copied().enumerate() {
                    let label = action.label();
                    let mut chars = label.chars();
                    let display = chars.next().map_or_else(String::new, |first| {
                        first.to_uppercase().collect::<String>() + chars.as_str()
                    });
                    entries.push(ActionEntry::new(
                        ActionId::WindowAction(index as u8),
                        display,
                    ));
                }
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                for (index, (_, label)) in s.unix_window_action_entries().into_iter().enumerate() {
                    entries.push(ActionEntry::new(
                        ActionId::UnixWindowCommand(index as u8),
                        label,
                    ));
                }
            } else if let Some(raw) = row.command_id.as_deref() {
                let special = raw;
                let is_special = matches!(
                    special,
                    "settings"
                        | "new-preset"
                        | "new-layout"
                        | "capture-layout"
                        | "presets"
                        | "layouts"
                        | "choose-display"
                        | "move-exact"
                        | "resize-exact"
                        | "window-grid"
                );
                let primary_label = row
                    .operation
                    .map(|operation| operation.primary().to_owned())
                    .unwrap_or_else(|| match special {
                        "settings" => "Open Settings".to_owned(),
                        "new-preset" => "Create Command".to_owned(),
                        "new-layout" => "New Layout".to_owned(),
                        "capture-layout" => "Capture Layout".to_owned(),
                        "move-exact" => "Move Window".to_owned(),
                        "resize-exact" => "Resize Window".to_owned(),
                        "window-grid" => "Toggle Grid".to_owned(),
                        _ if s.window.settings.layouts.contains_key(special) => {
                            "Apply Layout".to_owned()
                        }
                        _ => "Run Command".to_owned(),
                    });
                entries.push(ActionEntry::new(ActionId::Primary, primary_label));
                if let Ok(id) = CommandId::new(format!("window:{raw}")) {
                    target_id = id;
                    if !is_special {
                        entries.push(ActionEntry::new(
                            ActionId::ConfigureWindowCommand,
                            "Configure…",
                        ));
                    }
                    if !matches!(
                        special,
                        "settings" | "presets" | "layouts" | "choose-display"
                    ) {
                        entries.push(ActionEntry::new(
                            ActionId::DuplicateWindowCommand,
                            "Duplicate",
                        ));
                    }
                }
                let favorite_ok = row.operation.is_some()
                    || s.window.settings.layouts.contains_key(special)
                    || s.window.settings.presets.contains_key(special)
                    || ansa_platform_api::window::management::command(special).is_some();
                if favorite_ok {
                    let favorite = s
                        .window
                        .settings
                        .commands
                        .get(special)
                        .is_some_and(|prefs| prefs.favorite);
                    entries.push(ActionEntry::new(
                        ActionId::ToggleFavorite,
                        if favorite { "Unfavorite" } else { "Favorite" },
                    ));
                }
            } else {
                entries.push(ActionEntry::new(ActionId::Primary, "Run Command"));
            }
        }
        FeatureKind::Extensions => {
            let mode = match s.local.mode.as_ref()? {
                crate::features::FeatureMode::Extensions(mode) => mode,
                _ => return None,
            };
            match &mode.view {
                crate::extensions::ExtensionView::Manager => {
                    let extension = s.selected_manager_extension()?;
                    target_id = CommandId::from_parts("extension", &extension.id).ok()?;
                    entries.push(ActionEntry::new(
                        ActionId::Primary,
                        if extension.enabled {
                            "Open Extension"
                        } else {
                            "Enable Extension"
                        },
                    ));
                    entries.push(ActionEntry::new(
                        ActionId::ToggleExtension,
                        if extension.enabled {
                            "Disable Extension"
                        } else {
                            "Enable Extension"
                        },
                    ));
                    entries.push(ActionEntry::new(ActionId::CopyTarget, "Copy Extension ID"));
                }
                crate::extensions::ExtensionView::Detail { id } => {
                    target_id = CommandId::from_parts("extension", id).ok()?;
                    if mode.is_running() {
                        entries.push(ActionEntry::new(ActionId::Primary, "Cancel Run"));
                    } else if let Some(result) = mode.selected_result() {
                        use std::hash::{DefaultHasher, Hash, Hasher};
                        let mut identity = DefaultHasher::new();
                        (id, &result.id, &result.target).hash(&mut identity);
                        target_id =
                            CommandId::new(format!("extension-result:{:x}", identity.finish()))
                                .ok()?;
                        entries.push(ActionEntry::new(
                            ActionId::Primary,
                            result.action.primary_label(),
                        ));
                        entries.push(ActionEntry::new(
                            ActionId::CopyTarget,
                            if matches!(result.action, ansa_extensions::ExtensionAction::Run { .. })
                            {
                                "Copy Command"
                            } else {
                                "Copy Target"
                            },
                        ));
                        for (index, secondary) in result
                            .secondary_actions
                            .iter()
                            .take(usize::from(u8::MAX) + 1)
                            .enumerate()
                        {
                            entries.push(ActionEntry::new(
                                ActionId::ExtensionAction(index as u8),
                                secondary.label.clone(),
                            ));
                        }
                    }
                    let sections = s.extension_section_options();
                    if !sections.is_empty() {
                        entries.push(ActionEntry::new(
                            ActionId::ExtensionSection(0),
                            "Show All Sections",
                        ));
                        for (index, section) in sections.into_iter().enumerate() {
                            entries.push(ActionEntry::new(
                                ActionId::ExtensionSection(index + 1),
                                format!("Show Section: {section}"),
                            ));
                        }
                    }
                    entries.push(ActionEntry::new(
                        ActionId::ToggleExtension,
                        "Disable Extension",
                    ));
                }
            }
            entries.push(ActionEntry::new(
                ActionId::ConfigureCommand,
                "Configure Extension…",
            ));
        }
        FeatureKind::Camera => {
            let mode = match s.local.mode.as_ref()? {
                crate::features::FeatureMode::Camera(mode) => mode,
                _ => return None,
            };
            entries.push(ActionEntry::new(ActionId::Primary, "Take Photo"));
            entries.push(ActionEntry::new(
                ActionId::CopyTarget,
                if mode.mirror_enabled() {
                    "Turn Mirror Off"
                } else {
                    "Mirror Video"
                },
            ));
            if mode.device_count() > 1 {
                entries.push(ActionEntry::new(
                    ActionId::QuickLookClipboard,
                    "Switch Camera",
                ));
                for (index, device) in mode.devices().iter().enumerate() {
                    let current = mode.selected_id() == Some(device.id.as_str());
                    entries.push(ActionEntry::new(
                        ActionId::WindowAction(index as u8),
                        format!(
                            "Use Camera: {}{}",
                            device.name,
                            if current { " (Current)" } else { "" }
                        ),
                    ));
                }
            }
            if mode.can_retry() {
                entries.push(ActionEntry::new(ActionId::CancelRun, "Try Again"));
            }
            if mode.has_saved_photo() {
                entries.push(ActionEntry::new(ActionId::OpenClipboardFile, "Open Photo"));
                entries.push(ActionEntry::new(
                    ActionId::ShowClipboardFile,
                    "Show Photo in Folder",
                ));
            }
        }
    }
    if entries.is_empty() {
        return None;
    }
    Some((
        PanelTarget::Command {
            id: target_id,
            token,
        },
        entries,
    ))
}

/// Restores keyboard focus after closing an action panel. Camera has no
/// search field in its header, so focus returns to the surface itself.
fn focus_feature_or_search(s: &Launcher, tx: &mut Tx) {
    match s.active_feature_kind() {
        Some(FeatureKind::Camera) => {}
        Some(_) => tx.focus("feature-search", false),
        None => tx.focus("search", false),
    }
}

pub(crate) fn toggle_actions(s: &mut Launcher, tx: &mut Tx) {
    if s.panel.is_some() {
        s.panel = None;
        focus_feature_or_search(s, tx);
        return;
    }
    if let Some((target, entries)) = feature_action_entries(s) {
        s.panel = Some(open_action_panel(target, entries));
        s.action_edit = rune::TextEdit::new("");
        s.action_edit.focused = true;
        tx.focus("action-search", false);
        return;
    }
    let query = s.query.text.clone();
    let calculator = matches!(route_query(&query), QueryRoute::Calculator(_));
    if calculator {
        if !matches!(route_query(&query), QueryRoute::Calculator(Ok(_))) {
            s.status = "No calculator result to act on".to_owned();
            return;
        }
        let entries = vec![ActionEntry::new(ActionId::Primary, "Copy Result")];
        let target = PanelTarget::Calculator {
            expression: query,
            token: s.engine.query_token(),
        };
        s.panel = Some(open_action_panel(target, entries));
        s.action_edit = rune::TextEdit::new("");
        s.action_edit.focused = true;
        tx.focus("action-search", false);
        return;
    }
    let command = if s.query.text.trim().is_empty() {
        s.home.model.rows.get(s.home_selected).cloned()
    } else {
        s.engine.selected().cloned()
    };
    let Some(command) = command else {
        s.status = "Nothing selected".to_owned();
        return;
    };
    let mut entries = vec![
        ActionEntry::new(
            ActionId::Primary,
            crate::result_presentation::command(&command)
                .primary
                .unwrap_or("Run"),
        ),
        ActionEntry::new(
            ActionId::CopyTarget,
            crate::result_presentation::copy_action(&command).unwrap_or("Copy"),
        ),
        ActionEntry::new(ActionId::CopyName, "Copy Name"),
    ];
    if let ansa_domain::CommandKind::Application { path } = &command.kind {
        let entry = s
            .native_entries
            .iter()
            .find(|entry| entry.id == command.id.as_str());
        if let Some(entry) = entry.filter(|entry| entry.broken.is_none()) {
            entries.insert(
                1,
                ActionEntry::new(
                    ActionId::RelaunchApplication,
                    if cfg!(target_os = "macos") {
                        "Open New Application Instance"
                    } else {
                        "Launch Application Again"
                    },
                ),
            );
            if cfg!(windows) && !entry.packaged {
                entries.push(ActionEntry::new(
                    ActionId::RunAsAdministrator,
                    "Run as Administrator",
                ));
                entries.push(ActionEntry::new(
                    ActionId::RunAsDifferentUser,
                    "Run as Different User",
                ));
            }
        }
        if std::path::Path::new(path).is_absolute() {
            let label = if cfg!(target_os = "macos") {
                "Show in Finder"
            } else if cfg!(windows) {
                "Show in File Explorer"
            } else {
                "Show in File Manager"
            };
            entries.push(ActionEntry::new(ActionId::RevealApplication, label));
        }
        if entry
            .and_then(|entry| entry.working_directory.as_deref())
            .is_some_and(|directory| std::path::Path::new(directory).is_dir())
        {
            entries.push(ActionEntry::new(
                ActionId::OpenApplicationWorkingDirectory,
                "Open Working Directory",
            ));
        }
        if s.driver.is_some() {
            entries.push(ActionEntry::new(
                ActionId::ToggleApplicationGame,
                if s.home
                    .history
                    .game_applications
                    .contains(command.id.as_str())
                {
                    "Stop Treating as Game"
                } else {
                    "Treat as Game"
                },
            ));
            entries.push(ActionEntry::new(
                ActionId::DisableApplication,
                "Disable Command",
            ));
        }
        if cfg!(windows) {
            entries.push(ActionEntry::new(
                ActionId::ManageInstalledApps,
                "Uninstall via Installed Apps…",
            ));
        }
        entries.push(ActionEntry::new(
            ActionId::ConfigureCommand,
            "Configure Command…",
        ));
        entries.push(ActionEntry::new(
            ActionId::ShowAdvancedOptions,
            "Show Advanced Options…",
        ));
    } else if command.id.namespace() == "extension" {
        entries.push(ActionEntry::new(
            ActionId::ConfigureCommand,
            "Configure Extension…",
        ));
    } else if matches!(command.kind, ansa_domain::CommandKind::Quicklink { .. }) {
        entries.push(ActionEntry::new(
            ActionId::ConfigureCommand,
            "Configure Command…",
        ));
    }
    if ansa_alpha::deeplink::is_linkable(&command)
        && ansa_alpha::deeplink::command_url(&command).is_some()
    {
        entries.push(ActionEntry::new(ActionId::CopyDeeplink, "Copy Deeplink"));
    }
    if favoriteable(&command) {
        let favorite = s
            .home
            .history
            .favorites
            .iter()
            .any(|id| id == command.id.as_str());
        entries.push(
            ActionEntry::new(
                ActionId::ToggleFavorite,
                if favorite {
                    "Remove Favorite"
                } else {
                    "Add to Favorites"
                },
            )
            .with_shortcut("Ctrl F"),
        );
        if favorite {
            entries.push(ActionEntry::new(
                ActionId::MoveFavoriteUp,
                "Move Favorite Up",
            ));
            entries.push(ActionEntry::new(
                ActionId::MoveFavoriteDown,
                "Move Favorite Down",
            ));
        }
        if command.id.namespace() != "snippet" && command.id.namespace() != "script" {
            entries.push(ActionEntry::new(ActionId::AssignAlias, "Assign Alias…"));
        }
    }
    if command.id.namespace() == "script" {
        entries.push(ActionEntry::new(ActionId::EditScript, "Edit Script"));
        if s.script_running() {
            entries.push(ActionEntry::new(ActionId::CancelRun, "Cancel Run"));
        }
    }
    if command.id.namespace() == "window" {
        entries.push(ActionEntry::new(
            ActionId::ConfigureWindowCommand,
            "Configure Window Command…",
        ));
        entries.push(ActionEntry::new(
            ActionId::DuplicateWindowCommand,
            "Duplicate Window Command",
        ));
        entries.push(ActionEntry::new(
            ActionId::WindowManagementSettings,
            "Window Management Settings…",
        ));
    }
    if !s.home.history.usage.is_empty() {
        entries.push(ActionEntry::new(ActionId::ResetRanking, "Reset Ranking"));
    }
    if command.id.as_str() == crate::daily::CAMERA_COMMAND_ID {
        entries.push(
            ActionEntry::new(ActionId::ConfigureWindowCommand, "Configure Command")
                .with_shortcut("Ctrl ,"),
        );
    }
    let target = PanelTarget::Command {
        id: command.id.clone(),
        token: s.engine.query_token(),
    };
    s.panel = Some(open_action_panel(target, entries));
    s.action_edit = rune::TextEdit::new("");
    s.action_edit.focused = true;
    tx.focus("action-search", false);
}

fn open_action_panel(target: PanelTarget, mut entries: Vec<ActionEntry>) -> ActionPanel {
    // Allocate once per invocation, before filtering, so search never changes
    // the key assigned to an action. Leave existing direct shortcuts intact.
    let mut keys = "1234567890abdefijlmoprsuvwxyz".chars();
    for entry in &mut entries {
        if entry.shortcut.as_deref() == Some("Space") {
            entry.shortcut = None;
        }
        if entry.shortcut.is_none() {
            entry.shortcut = match entry.id {
                ActionId::Primary => None,
                ActionId::CopyTarget => Some("Ctrl+Shift+C".to_owned()),
                ActionId::CopyName => Some("Ctrl+Shift+N".to_owned()),
                _ => keys.next().map(|key| format!("Ctrl+Shift+{key}")),
            };
        }
    }
    ActionPanel::open(target, entries)
}

fn execute_action_shortcut(s: &mut Launcher, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(panel) = s.panel.as_ref() else {
        return false;
    };
    if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
        return false;
    }
    let Some(action) = panel.visible_entries().iter().find(|entry| {
        entry
            .shortcut
            .as_deref()
            .and_then(parse_action_shortcut)
            .is_some_and(|chord| chord.matches_tx(ev, tx))
    }) else {
        return false;
    };
    execute_action_id(s, Some(action.id), panel.target().clone(), tx);
    true
}

fn parse_action_shortcut(label: &str) -> Option<rune::Chord> {
    rune::Chord::parse(&label.replace("Ctrl", "mod").replace(' ', "+")).ok()
}

#[cfg(test)]
#[test]
fn shortcuts_are_distinct_and_stable_when_the_panel_is_filtered() {
    let engine = ansa_core::Engine::new(Vec::new());
    let target = PanelTarget::Calculator {
        expression: "=1+1".to_owned(),
        token: engine.query_token(),
    };
    let mut panel = open_action_panel(
        target,
        vec![
            ActionEntry::new(ActionId::Primary, "Open"),
            ActionEntry::new(ActionId::CopyName, "Copy Name"),
            ActionEntry::new(ActionId::CopyTarget, "Copy Target"),
            ActionEntry::new(ActionId::CopyDeeplink, "Copy Deeplink"),
            ActionEntry::new(ActionId::ToggleFavorite, "Add to Favorites").with_shortcut("Ctrl F"),
        ],
    );
    let shortcuts: std::collections::HashSet<_> = panel
        .entries()
        .iter()
        .filter_map(|entry| entry.shortcut.as_deref())
        .collect();
    assert_eq!(shortcuts.len(), 4);
    assert!(
        shortcuts
            .iter()
            .all(|label| parse_action_shortcut(label).is_some())
    );
    let shortcut = panel.entries()[3].shortcut.clone();
    panel.set_query("deeplink");
    assert_eq!(panel.selected().unwrap().shortcut, shortcut);
}

#[cfg(test)]
#[test]
fn action_shortcuts_use_the_platform_primary_modifier() {
    let chord = parse_action_shortcut("Ctrl+Shift+1").unwrap();
    for (platform, mods) in [
        (rune::KeyPlatform::Mac, rune::Mods::LOGO),
        (rune::KeyPlatform::Windows, rune::Mods::CTRL),
        (rune::KeyPlatform::Linux, rune::Mods::CTRL),
    ] {
        let event = KeyEvent {
            key: Key::Command('1'),
            mods: mods | rune::Mods::SHIFT,
        };
        assert!(chord.matches_on(&event, platform));
    }
}
pub(crate) fn execute_panel_action(s: &mut Launcher, tx: &mut Tx) {
    let Some(panel) = s.panel.as_ref() else {
        return;
    };
    execute_action_id(s, panel.selected_id(), panel.target().clone(), tx);
}

pub(crate) fn execute_action_id_pub(
    s: &mut Launcher,
    action: Option<ActionId>,
    target: PanelTarget,
    tx: &mut Tx,
) {
    execute_action_id(s, action, target, tx);
}

fn execute_action_id(s: &mut Launcher, action: Option<ActionId>, target: PanelTarget, tx: &mut Tx) {
    if action.is_none() {
        return;
    }
    if !action_target_is_current(s, &target) {
        s.panel = None;
        s.status = "Selection changed. Reopen Actions to try again.".to_owned();
        focus_feature_or_search(s, tx);
        return;
    }
    if let Some((_, entries)) = feature_action_entries(s)
        && !entries.iter().any(|entry| Some(entry.id) == action)
    {
        s.panel = None;
        focus_feature_or_search(s, tx);
        return;
    }
    if s.active_feature_kind() == Some(FeatureKind::Camera) {
        s.panel = None;
        match action {
            Some(ActionId::Primary) => s.camera_take_photo(tx),
            Some(ActionId::CopyTarget) => s.camera_toggle_mirror(),
            Some(ActionId::QuickLookClipboard) => s.camera_cycle(1),
            Some(ActionId::WindowAction(index)) => s.camera_select_index(index as usize),
            Some(ActionId::OpenClipboardFile) => s.camera_open_photo(),
            Some(ActionId::ShowClipboardFile) => s.camera_reveal_photo(),
            Some(ActionId::CancelRun) => s.camera_retry(),
            _ => {}
        }
        return;
    }
    dispatch_action(s, action, target, tx);
}

pub(crate) fn action_target_is_current(s: &Launcher, target: &PanelTarget) -> bool {
    if s.active_feature_kind().is_some() {
        feature_action_entries(s).is_some_and(|(current, _)| &current == target)
    } else {
        let selected = if s.query.text.trim().is_empty() {
            s.home.model.rows.get(s.home_selected)
        } else {
            s.engine.selected()
        };
        target.validates_current(
            s.engine.query_token(),
            selected.map(|command| &command.id),
            &s.query.text,
        )
    }
}

fn dispatch_action(s: &mut Launcher, action: Option<ActionId>, target: PanelTarget, tx: &mut Tx) {
    match action {
        Some(action @ (ActionId::CreateSnippet | ActionId::CreateScript)) => {
            s.panel = None;
            s.form_begin_new(action == ActionId::CreateSnippet);
            focus_form_field(s, tx);
        }
        Some(ActionId::CycleClipboardFilter) => {
            s.panel = None;
            s.cycle_clipboard_type_filter();
            focus_feature_or_search(s, tx);
        }
        Some(ActionId::ExtensionSection(index)) => {
            s.panel = None;
            let section = index
                .checked_sub(1)
                .and_then(|index| s.extension_section_options().into_iter().nth(index));
            if index == 0 || section.is_some() {
                s.set_extension_section_filter(section);
            }
            focus_feature_or_search(s, tx);
        }
        Some(ActionId::Primary) => {
            s.panel = None;
            activate(s, tx);
        }
        Some(ActionId::CopyTarget) => {
            s.panel = None;
            match s.active_feature_kind() {
                Some(FeatureKind::Clipboard) => {
                    if let Some(id) = s.selected_clipboard_id() {
                        s.clipboard_copy_action(id, false, tx);
                    }
                }
                Some(FeatureKind::Snippets) => {
                    let selected = match s.local.mode.as_ref() {
                        Some(crate::features::FeatureMode::Snippets(mode)) => {
                            mode.rows().get(mode.selected()).map(|row| row.id.clone())
                        }
                        _ => None,
                    };
                    if let Some(id) = selected {
                        s.snippet_action(&id, false, tx);
                    }
                }
                Some(FeatureKind::Extensions) => {
                    if let Some(value) = s.extension_copy_value() {
                        match s.copy_text(&value) {
                            Ok(()) => {
                                s.status = format!(
                                    "Copied {}",
                                    ansa_extensions::truncate_chars(&value, 60)
                                );
                            }
                            Err(error) => s.status = format!("Copy failed: {error}"),
                        }
                    }
                }
                _ => copy_target(s),
            }
        }
        Some(ActionId::CopyDeeplink) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                let url = s
                    .resolve_linkable_root_command(&id)
                    .and_then(|command| ansa_alpha::deeplink::command_url(&command));
                match url {
                    Some(url) => match s.copy_text(&url) {
                        Ok(()) => s.status = "Copied deeplink".to_owned(),
                        Err(error) => s.status = format!("Copy failed: {error}"),
                    },
                    None => {
                        s.status = "That command link is no longer available.".to_owned();
                    }
                }
            }
        }
        Some(action @ (ActionId::ConfigureCommand | ActionId::ShowAdvancedOptions)) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                let command_id = match s.local.mode.as_ref() {
                    Some(crate::features::FeatureMode::Extensions(mode)) => {
                        mode.extension_id().map(|id| format!("extension:{id}"))
                    }
                    _ => None,
                };
                s.open_settings_for_command(command_id.as_deref().unwrap_or(id.as_str()), tx);
                s.settings.show_application_details = action == ActionId::ShowAdvancedOptions;
            }
        }
        Some(ActionId::DisableApplication) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                s.toggle_application_enabled(&id);
            }
            focus_feature_or_search(s, tx);
        }
        Some(ActionId::ToggleApplicationGame) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                s.toggle_application_game(&id);
            }
            focus_feature_or_search(s, tx);
        }
        Some(
            action @ (ActionId::CopyName
            | ActionId::RevealApplication
            | ActionId::OpenApplicationWorkingDirectory
            | ActionId::RelaunchApplication
            | ActionId::RunAsAdministrator
            | ActionId::RunAsDifferentUser
            | ActionId::ManageInstalledApps),
        ) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                execute_application_action(s, action, &id, tx);
            }
        }
        Some(ActionId::ToggleFavorite) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                if s.active_feature_kind() == Some(FeatureKind::Windows) {
                    s.toggle_window_favorite(id.local());
                } else {
                    s.toggle_favorite(&id);
                    s.refresh_home();
                }
            }
        }
        Some(ActionId::MoveFavoriteUp) => {
            s.panel = None;
            move_favorite(s, &target, true);
        }
        Some(ActionId::MoveFavoriteDown) => {
            s.panel = None;
            move_favorite(s, &target, false);
        }
        Some(ActionId::AssignAlias) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                let existing = s
                    .home
                    .history
                    .aliases
                    .get(id.as_str())
                    .cloned()
                    .unwrap_or_default();
                s.alias_edit = rune::TextEdit::new(existing);
                s.alias_edit.focused = true;
                s.home.alias_target = Some(id);
                s.status = "Type an alias and press Enter".to_owned();
                tx.focus("alias-input", false);
            }
        }
        Some(ActionId::ResetRanking) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                s.home.history.usage.remove(id.as_str());
                if let Some(driver) = s.driver.as_ref() {
                    let revision = driver
                        .get_setting(ansa_storage::SettingKey::LauncherHistory)
                        .ok()
                        .flatten()
                        .and_then(|snapshot| snapshot.revision);
                    let _ = driver.set_setting(
                        ansa_storage::SettingKey::LauncherHistory,
                        &ansa_storage::SettingValue::LauncherHistory(s.home.history.clone()),
                        revision,
                    );
                }
                s.refresh_home();
                s.status = format!("Reset ranking for {}", id.as_str());
            }
        }
        Some(ActionId::EditScript) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target
                && s.active_feature_kind() != Some(FeatureKind::Scripts)
            {
                s.enter_feature(FeatureKind::Scripts, "", tx);
                if let Some(mode) = s.local.mode.as_mut() {
                    mode.set_query(id.local());
                }
            }
            s.form_begin_edit(false, false);
            if s.local.form.is_some() {
                let target = format!(
                    "form-field-{}",
                    s.local.form.as_ref().map_or(0, |form| form.focus)
                );
                tx.focus(target, false);
            }
        }
        Some(ActionId::CancelRun) => {
            s.panel = None;
            if s.active_feature_kind() == Some(FeatureKind::Extensions) {
                s.cancel_extension_run();
            } else {
                s.cancel_active_script();
            }
        }
        Some(ActionId::ToggleExtension) => {
            s.panel = None;
            s.toggle_selected_extension(tx);
        }
        Some(ActionId::ExtensionAction(index)) => {
            s.panel = None;
            s.execute_extension_secondary(index as usize);
        }
        Some(ActionId::ConfigureWindowCommand) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                if id.as_str() == crate::daily::CAMERA_COMMAND_ID {
                    s.open_camera_settings(tx);
                } else {
                    s.configure_window_command(id.local(), tx);
                }
            }
        }
        Some(ActionId::DuplicateWindowCommand) => {
            s.panel = None;
            if let PanelTarget::Command { id, .. } = target {
                s.duplicate_window_command(id.local(), tx);
            }
        }
        Some(ActionId::WindowManagementSettings) => {
            s.panel = None;
            s.open_window_editor(crate::window_editor::EditorKind::Settings, tx);
        }
        Some(ActionId::EditClipboard) => {
            s.panel = None;
            s.open_clipboard_editor();
            if s.local.clipboard_edit.is_some() {
                tx.focus("clipboard-edit", false);
            }
        }
        Some(ActionId::ToggleClipboardPin) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                let pinned = s
                    .local
                    .mode
                    .as_ref()
                    .and_then(|mode| match mode {
                        crate::features::FeatureMode::Clipboard(mode) => {
                            mode.selected().map(|row| !row.pinned)
                        }
                        _ => None,
                    })
                    .unwrap_or(false);
                if let Some(service) = s.local.clipboard.as_mut() {
                    let _ = service.pin_at(id, pinned, crate::features::unix_now());
                }
                let query = s.feature_edit.text.clone();
                s.refresh_clipboard_rows(&query);
                s.load_clipboard_preview();
            }
        }
        Some(ActionId::DeleteClipboard) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.delete_clipboard_item(id);
                let query = s.feature_edit.text.clone();
                s.refresh_clipboard_rows(&query);
                s.rebuild_feature_providers();
            }
        }
        Some(ActionId::PasteClipboardKeepOpen) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.clipboard_paste_action(id, true, tx);
            }
        }
        Some(ActionId::PasteClipboardPlainText) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.clipboard_paste_plain_text_action(id, false, tx);
            }
        }
        Some(ActionId::CopyClipboardPlainText) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.clipboard_copy_plain_text_action(id, false, tx);
            }
        }
        Some(ActionId::CopyClipboardText) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.clipboard_copy_text_action(id, false, tx);
            }
        }
        Some(ActionId::CopyClipboardPath) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.clipboard_copy_path_action(id, tx);
            }
        }
        Some(ActionId::OpenClipboardFile) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.clipboard_open_file_action(id);
            }
        }
        Some(ActionId::ShowClipboardFile) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.clipboard_show_file_action(id);
            }
        }
        Some(ActionId::ClearClipboardHistory) => {
            s.panel = None;
            s.local.clipboard_confirm = Some(crate::features::ClipboardConfirm::ClearHistory);
        }
        Some(ActionId::DeleteAllClipboard) => {
            s.panel = None;
            s.local.clipboard_confirm = Some(crate::features::ClipboardConfirm::DeleteAll);
        }
        Some(ActionId::QuickLookClipboard) => {
            s.panel = None;
            s.open_quick_look();
        }
        Some(ActionId::MoveClipboardPinUp) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.move_clipboard_pin(id, -1);
            }
        }
        Some(ActionId::MoveClipboardPinDown) => {
            s.panel = None;
            if let Some(id) = s.selected_clipboard_id() {
                s.move_clipboard_pin(id, 1);
            }
        }
        Some(ActionId::EditSnippet) => {
            s.panel = None;
            s.form_begin_edit(true, false);
            focus_form_field(s, tx);
        }
        Some(ActionId::DuplicateSnippet) => {
            s.panel = None;
            s.form_begin_edit(true, true);
            focus_form_field(s, tx);
        }
        Some(ActionId::DeleteSnippet) | Some(ActionId::DeleteScript) => {
            s.panel = None;
            s.delete_selected_collection();
        }
        Some(ActionId::DuplicateScript) => {
            s.panel = None;
            s.form_begin_edit(false, true);
            focus_form_field(s, tx);
        }
        Some(ActionId::WindowAction(index)) => {
            s.panel = None;
            if let Some(action) = WindowAction::ALL.get(index as usize).copied()
                && let Some(crate::features::FeatureMode::Windows(mode)) = s.local.mode.as_ref()
                && let Some(row) = mode.selected()
            {
                let id = row.id;
                s.window_action_on(id, action);
            }
        }
        Some(ActionId::UnixWindowCommand(index)) => {
            s.panel = None;
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            {
                let command = s
                    .unix_window_action_entries()
                    .get(index as usize)
                    .map(|(id, _)| *id);
                let selected = match s.local.mode.as_ref() {
                    Some(crate::features::FeatureMode::Windows(mode)) => {
                        mode.selected().map(|row| (row.id, row.pid))
                    }
                    _ => None,
                };
                if let Some(command) = command {
                    s.execute_unix_window_command(command, selected, tx);
                }
            }
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            let _ = index;
        }
        _ => {
            s.panel = None;
        }
    }
}

fn execute_application_action(s: &mut Launcher, action: ActionId, id: &CommandId, tx: &mut Tx) {
    let Some(command) = s.engine.catalog().iter().find(|command| &command.id == id) else {
        return;
    };
    if action == ActionId::CopyName {
        let title = command.title.clone();
        s.status = match s.copy_text(&title) {
            Ok(()) => format!("Copied {title}"),
            Err(error) => format!("Copy failed: {error}"),
        };
        focus_feature_or_search(s, tx);
        return;
    }
    let ansa_domain::CommandKind::Application { path } = &command.kind else {
        return;
    };
    let entry = s
        .native_entries
        .iter()
        .find(|entry| entry.id == id.as_str());
    let result = match action {
        ActionId::RevealApplication => {
            let path = entry
                .and_then(|entry| entry.target.as_deref())
                .filter(|target| std::path::Path::new(target).exists())
                .unwrap_or(path);
            ansa_platform_api::reveal_in_file_manager(path)
        }
        ActionId::OpenApplicationWorkingDirectory => entry
            .and_then(|entry| entry.working_directory.as_deref())
            .filter(|directory| std::path::Path::new(directory).is_dir())
            .ok_or_else(|| "The application's working directory is unavailable".to_owned())
            .and_then(ansa_platform_api::open_path),
        ActionId::RelaunchApplication => entry
            .ok_or_else(|| "Refresh Applications to update this launch target".to_owned())
            .and_then(ansa_platform_api::launch_another_instance),
        #[cfg(windows)]
        ActionId::RunAsAdministrator | ActionId::RunAsDifferentUser => {
            ansa_platform_windows::open_application_as(path, action == ActionId::RunAsDifferentUser)
        }
        #[cfg(windows)]
        ActionId::ManageInstalledApps => ansa_platform_windows::open_installed_apps(),
        _ => return,
    };
    match result {
        Ok(()) => s.dismiss(true),
        Err(error) => {
            s.status = error;
            focus_feature_or_search(s, tx);
        }
    }
}

fn focus_form_field(s: &mut Launcher, tx: &mut Tx) {
    if s.local.form.is_some() {
        let focus = s.local.form.as_ref().map_or(0, |form| form.focus);
        tx.focus(format!("form-field-{focus}"), false);
    }
}

fn move_favorite(s: &mut Launcher, target: &PanelTarget, up: bool) {
    let PanelTarget::Command { id, .. } = target else {
        return;
    };
    let Some(index) = s
        .home
        .history
        .favorites
        .iter()
        .position(|favorite| favorite == id.as_str())
    else {
        return;
    };
    let swap = if up {
        index.checked_sub(1)
    } else if index + 1 < s.home.history.favorites.len() {
        Some(index + 1)
    } else {
        None
    };
    if let Some(swap) = swap {
        s.home.history.favorites.swap(index, swap);
        if let Some(driver) = s.driver.as_ref() {
            let revision = driver
                .get_setting(ansa_storage::SettingKey::LauncherHistory)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision);
            let _ = driver.set_setting(
                ansa_storage::SettingKey::LauncherHistory,
                &ansa_storage::SettingValue::LauncherHistory(s.home.history.clone()),
                revision,
            );
        }
        s.refresh_home();
    }
}

impl Launcher {
    pub(crate) fn save_alias(&mut self) {
        let Some(id) = self.home.alias_target.take() else {
            return;
        };
        let alias = self.alias_edit.text.trim().to_owned();
        if alias.is_empty() {
            self.home.history.aliases.remove(id.as_str());
        } else {
            self.home
                .history
                .aliases
                .insert(id.as_str().to_owned(), alias.clone());
        }
        if let Some(driver) = self.driver.as_ref() {
            let revision = driver
                .get_setting(ansa_storage::SettingKey::LauncherHistory)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision);
            let _ = driver.set_setting(
                ansa_storage::SettingKey::LauncherHistory,
                &ansa_storage::SettingValue::LauncherHistory(self.home.history.clone()),
                revision,
            );
        }
        self.alias_edit = rune::TextEdit::new("");
        self.status = if alias.is_empty() {
            "Alias removed".to_owned()
        } else {
            format!("Alias set: {alias}")
        };
    }

    pub(crate) fn form_move_focus(&mut self, forward: bool, tx: &mut Tx) {
        let Some(form) = self.local.form.as_mut() else {
            return;
        };
        let order = form.tab_order();
        let current = order
            .iter()
            .position(|index| *index == form.focus)
            .unwrap_or(0);
        let next = if forward {
            (current + 1) % order.len()
        } else {
            (current + order.len() - 1) % order.len()
        };
        form.focus = order[next];
        let key = form.focus;
        tx.focus(format!("form-field-{key}"), false);
    }

    pub(crate) fn on_action_query_changed(&mut self) {
        let query = self.action_edit.text.clone();
        if let Some(panel) = self.panel.as_mut() {
            panel.set_query(&query);
        }
    }

    pub(crate) fn cancel_active_script(&mut self) {
        if let Some((run, _)) = self.local.active_run.take() {
            let _ = self.local.runner.cancel(run);
            self.local.active_script_id = None;
            self.status = "Script cancelled".to_owned();
            self.refresh_home();
        }
    }
}
