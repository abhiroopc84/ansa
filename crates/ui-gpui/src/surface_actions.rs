//! Visible action grids shared by the feature surfaces and keyboard slots.
//!
//! The grids expose the same real actions as the full Ctrl+K action menu;
//! everything else stays reachable through that menu.

use crate::Launcher;
use crate::feature_mode::{ClipboardMenuAction, FeatureMode, ScriptMenuAction, SnippetMenuAction};
use crate::visual::Icon;

#[derive(Clone)]
pub(crate) struct GridAction<A: Copy> {
    pub(crate) action: A,
    pub(crate) label: String,
    pub(crate) glyph: Icon,
    pub(crate) danger: bool,
}

pub(crate) fn clipboard_glyph(action: ClipboardMenuAction) -> Icon {
    match action {
        ClipboardMenuAction::Paste | ClipboardMenuAction::PasteKeepOpen => Icon::Right,
        ClipboardMenuAction::CopyAndClose
        | ClipboardMenuAction::Copy
        | ClipboardMenuAction::CopyPlainText
        | ClipboardMenuAction::CopyPath
        | ClipboardMenuAction::CopyLink
        | ClipboardMenuAction::CopyTextFromImage => Icon::Copy,
        ClipboardMenuAction::Edit => Icon::Edit,
        ClipboardMenuAction::Open
        | ClipboardMenuAction::OpenLink
        | ClipboardMenuAction::Preview
        | ClipboardMenuAction::ShowInFileManager => Icon::Open,
        ClipboardMenuAction::Pin => Icon::Pin,
        ClipboardMenuAction::Delete
        | ClipboardMenuAction::ClearHistory
        | ClipboardMenuAction::Clear => Icon::Trash,
        ClipboardMenuAction::Pause => Icon::Stop,
        ClipboardMenuAction::Private => Icon::Info,
        ClipboardMenuAction::CycleType => Icon::Layers,
        ClipboardMenuAction::Refresh => Icon::Refresh,
        ClipboardMenuAction::PasteSequential => Icon::Play,
    }
}

pub(crate) fn snippet_glyph(action: SnippetMenuAction) -> Icon {
    match action {
        SnippetMenuAction::Insert => Icon::Right,
        SnippetMenuAction::Copy | SnippetMenuAction::Duplicate => Icon::Copy,
        SnippetMenuAction::Edit => Icon::Edit,
        SnippetMenuAction::New => Icon::Plus,
        SnippetMenuAction::NewFromClipboard => Icon::Clipboard,
        SnippetMenuAction::Delete => Icon::Trash,
    }
}

pub(crate) fn script_glyph(action: ScriptMenuAction) -> Icon {
    match action {
        ScriptMenuAction::Run => Icon::Play,
        ScriptMenuAction::Cancel => Icon::Stop,
        ScriptMenuAction::Edit => Icon::Edit,
        ScriptMenuAction::Duplicate => Icon::Copy,
        ScriptMenuAction::New => Icon::Plus,
        ScriptMenuAction::ClearConsole => Icon::Refresh,
        ScriptMenuAction::Delete => Icon::Trash,
    }
}

pub(crate) fn clipboard_actions(launcher: &Launcher) -> Vec<GridAction<ClipboardMenuAction>> {
    let items = launcher.clipboard_menu_items();
    let has_row = matches!(
        launcher.local.mode.as_ref(),
        Some(FeatureMode::Clipboard(mode)) if mode.selected().is_some()
    );
    let desired: &[ClipboardMenuAction] = if has_row {
        &[
            ClipboardMenuAction::Paste,
            ClipboardMenuAction::PasteKeepOpen,
            ClipboardMenuAction::Copy,
            ClipboardMenuAction::CopyPlainText,
            ClipboardMenuAction::Edit,
            ClipboardMenuAction::Pin,
            ClipboardMenuAction::Delete,
        ]
    } else {
        &[
            ClipboardMenuAction::Pause,
            ClipboardMenuAction::Private,
            ClipboardMenuAction::ClearHistory,
            ClipboardMenuAction::Clear,
            ClipboardMenuAction::Refresh,
        ]
    };
    desired
        .iter()
        .filter_map(|action| {
            let (_, label) = items.iter().find(|(candidate, _)| candidate == action)?;
            Some(GridAction {
                action: *action,
                label: (*label).to_owned(),
                glyph: clipboard_glyph(*action),
                danger: matches!(
                    action,
                    ClipboardMenuAction::Delete
                        | ClipboardMenuAction::Clear
                        | ClipboardMenuAction::ClearHistory
                ),
            })
        })
        .collect()
}

pub(crate) fn snippet_selected(launcher: &Launcher) -> bool {
    matches!(
        launcher.local.mode.as_ref(),
        Some(FeatureMode::Snippets(mode)) if mode.selected_row().is_some()
    )
}

pub(crate) fn snippet_actions(launcher: &Launcher) -> Vec<GridAction<SnippetMenuAction>> {
    let items = launcher.snippet_menu_items();
    let selected = snippet_selected(launcher);
    let desired: &[SnippetMenuAction] = if selected {
        &[
            SnippetMenuAction::Insert,
            SnippetMenuAction::Copy,
            SnippetMenuAction::Edit,
            SnippetMenuAction::New,
        ]
    } else {
        &[SnippetMenuAction::New, SnippetMenuAction::NewFromClipboard]
    };
    desired
        .iter()
        .filter_map(|action| {
            let (_, label) = items.iter().find(|(candidate, _)| candidate == action)?;
            Some(GridAction {
                action: *action,
                label: (*label).to_owned(),
                glyph: snippet_glyph(*action),
                danger: false,
            })
        })
        .collect()
}

pub(crate) fn script_actions(launcher: &Launcher) -> Vec<GridAction<ScriptMenuAction>> {
    let items = launcher.script_menu_items();
    let selected = matches!(
        launcher.local.mode.as_ref(),
        Some(FeatureMode::Scripts(mode)) if mode.selected_row().is_some()
    );
    let desired: &[ScriptMenuAction] = if selected {
        &[
            ScriptMenuAction::Run,
            ScriptMenuAction::Cancel,
            ScriptMenuAction::Edit,
            ScriptMenuAction::Duplicate,
            ScriptMenuAction::New,
        ]
    } else {
        &[ScriptMenuAction::New]
    };
    let mut actions: Vec<GridAction<ScriptMenuAction>> = Vec::new();
    for action in desired {
        if let Some((_, label)) = items.iter().find(|(candidate, _)| candidate == action) {
            actions.push(GridAction {
                action: *action,
                label: (*label).to_owned(),
                glyph: script_glyph(*action),
                danger: false,
            });
        }
    }
    // When a script is running the primary tile is Cancel Active Run.
    if actions.is_empty()
        && let Some((_, label)) = items
            .iter()
            .find(|(candidate, _)| *candidate == ScriptMenuAction::Cancel)
    {
        actions.push(GridAction {
            action: ScriptMenuAction::Cancel,
            label: (*label).to_owned(),
            glyph: script_glyph(ScriptMenuAction::Cancel),
            danger: false,
        });
    }
    if actions.len() > 4 {
        actions.truncate(4);
    }
    actions
}
