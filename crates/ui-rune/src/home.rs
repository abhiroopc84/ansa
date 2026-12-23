//! Home surface state: curated rows, favourites, learned suggestions and preferences.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use ansa_core::MAX_USAGE_SIGNAL;
use ansa_domain::{Command, CommandId, CommandKind, SearchRole};
use ansa_search::SearchSignals;
use ansa_storage::{LauncherHistory, LauncherPreferences, LauncherUse, RootReset, WindowMode};

use crate::theme::{CONTENT_HEIGHT, HEADER_HEIGHT, QUICKBAR_HEIGHT};

pub(crate) const EXPANDED_HEIGHT: f32 = HEADER_HEIGHT + QUICKBAR_HEIGHT + CONTENT_HEIGHT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presentation {
    SearchOnly,
    Expanded,
}

impl Presentation {
    pub(crate) fn derive(query: bool, child: bool, overlay: bool, mode: WindowMode) -> Self {
        if query || child || overlay || mode == WindowMode::Expanded {
            Self::Expanded
        } else {
            Self::SearchOnly
        }
    }

    pub(crate) const fn height(self) -> f32 {
        match self {
            Self::SearchOnly => HEADER_HEIGHT + 2.0,
            Self::Expanded => EXPANDED_HEIGHT,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Runs,
    Favorites,
    Suggestions,
    Commands,
}

impl Section {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Runs => "Active Runs",
            Self::Favorites => "Favorites",
            Self::Suggestions => "Suggestions",
            Self::Commands => "Commands",
        }
    }
}

#[derive(Default, Clone)]
pub(crate) struct HomeModel {
    pub(crate) rows: Vec<Command>,
    /// Index into selectable rows, independent of the list's visual slots.
    pub(crate) headings: Vec<(usize, Section)>,
    pub(crate) favorites: Vec<Command>,
}

impl HomeModel {
    fn section(&mut self, section: Section, items: Vec<Command>) {
        if !items.is_empty() {
            self.headings.push((self.rows.len(), section));
            self.rows.extend(items);
        }
    }

    pub(crate) fn heading_for(&self, index: usize) -> Option<&'static str> {
        self.headings
            .iter()
            .rev()
            .find(|(start, _)| *start == index)
            .map(|(_, section)| section.label())
    }
}

#[derive(Default)]
pub(crate) struct Home {
    pub(crate) preferences: LauncherPreferences,
    pub(crate) history: LauncherHistory,
    pub(crate) model: HomeModel,
    pub(crate) alias_target: Option<CommandId>,
}

pub(crate) fn favoriteable(command: &Command) -> bool {
    !matches!(command.search_role, SearchRole::OpenWindow)
        && (matches!(
            command.kind,
            CommandKind::Application { .. }
                | CommandKind::Quicklink { .. }
                | CommandKind::Builtin(_)
        ) || matches!(
            command.id.namespace(),
            "snippet" | "script" | "window" | "extension"
        ) || command.id.as_str() == ansa_alpha::CLIPBOARD_MANAGE_COMMAND_ID)
}

pub(crate) fn current_hour() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 3600
}

fn suggestion_score(usage: LauncherUse, hour: u64) -> u64 {
    let freshness = 336_u64.saturating_sub(hour.saturating_sub(usage.last_used_hour));
    (100 * u64::from(usage.count.min(MAX_USAGE_SIGNAL))).isqrt() * freshness
}

fn safe_home_row(command: &Command) -> Command {
    let mut row = command.clone();
    row.subtitle = None;
    row
}

pub(crate) fn assemble_home(
    commands: impl Iterator<Item = Command>,
    preferences: &LauncherPreferences,
    history: &LauncherHistory,
    run: Option<Command>,
    hour: u64,
    running_script: Option<&str>,
) -> HomeModel {
    let commands: Vec<Command> = commands.collect();
    let mut available = HashMap::new();
    for command in commands.iter().filter(|command| favoriteable(command)) {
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
                if command.id.namespace() == "script" && running_script == Some(command.id.local())
                {
                    return None;
                }
                let score = suggestion_score(*usage, hour);
                (score > 0 && !used.contains(command.id.as_str())).then_some((
                    Reverse(score),
                    command.id.as_str(),
                    (*command).clone(),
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
                    safe_home_row(&command)
                })
                .collect(),
        );
    }
    if preferences.show_commands || model.rows.is_empty() {
        let curated = [
            ansa_alpha::CLIPBOARD_MANAGE_COMMAND_ID,
            ansa_alpha::SNIPPET_MANAGE_COMMAND_ID,
            ansa_alpha::SCRIPT_MANAGE_COMMAND_ID,
            ansa_alpha::WINDOW_CATALOG_COMMAND_ID,
            ansa_extensions::EXTENSION_MANAGE_COMMAND_ID,
            "ansa:settings",
            "builtin:settings",
            "ansa:about",
            "builtin:about",
        ];
        let mut rows = Vec::new();
        for id in curated {
            if let Some(command) = available.get(id)
                && used.insert(id)
            {
                rows.push(safe_home_row(command));
            }
            if rows.len() >= 6 {
                break;
            }
        }
        if rows.is_empty() {
            // First-use fallback: show the available curated commands even if the
            // user turned off sections, so Home is never an empty box.
            for command in commands
                .iter()
                .filter(|command| favoriteable(command))
                .take(8)
            {
                if used.insert(command.id.as_str()) {
                    rows.push(safe_home_row(command));
                }
            }
        }
        model.section(Section::Commands, rows);
    }
    model
}

/// A persisted usage/favorite snapshot translated into search signals.
pub(crate) fn search_signals(history: &LauncherHistory) -> SearchSignals {
    let mut signals = SearchSignals::default();
    for id in &history.favorites {
        if let Ok(command_id) = CommandId::new(id) {
            signals.set_favorite(&command_id, true);
        }
    }
    let hour = current_hour();
    for (id, usage) in &history.usage {
        if let Ok(command_id) = CommandId::new(id) {
            let _ = hour;
            signals.restore_use(
                command_id,
                usage.count.min(MAX_USAGE_SIGNAL),
                usage.last_used_hour,
            );
        }
    }
    signals
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum PreferenceControl {
    Compact,
    Expanded,
    Strip,
    Navigation,
    Favorites,
    Suggestions,
    Commands,
    Runs,
    QuickBar,
    QuickClipboard,
    QuickCalculator,
    QuickSnippets,
    QuickScripts,
    QuickWindows,
    Usage,
    WindowsKey,
    Reset,
    ClearUsage,
    RemoveMissing,
}

impl PreferenceControl {
    pub(crate) fn text(self, prefs: &LauncherPreferences) -> (&'static str, &'static str) {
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
            Self::QuickBar => ("Quick access bar", toggle(prefs.quick_bar)),
            Self::QuickClipboard => ("Quick bar: Clipboard", toggle(prefs.quick_bar_clipboard)),
            Self::QuickCalculator => ("Quick bar: Calculator", toggle(prefs.quick_bar_calculator)),
            Self::QuickSnippets => ("Quick bar: Snippets", toggle(prefs.quick_bar_snippets)),
            Self::QuickScripts => ("Quick bar: Scripts", toggle(prefs.quick_bar_scripts)),
            Self::QuickWindows => ("Quick bar: Windows", toggle(prefs.quick_bar_windows)),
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
