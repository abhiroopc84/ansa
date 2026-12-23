//! Window management catalog state, editor and durable preferences for the
//! Rune launcher. This is the Rune-side equivalent of the GPUI window editor:
//! it owns custom commands, saved layouts, per-command shortcuts and the
//! transactional editor state, while geometry stays in platform-api.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ansa_alpha::window_settings::{
    self, CommandPreferences, CustomCommand, LayoutWindow, SavedLayout, WindowSettings,
};
use ansa_platform_api::hotkey::{HotkeyBinding, HotkeyRegistration};
use ansa_platform_api::window::WorkArea;
use ansa_platform_api::window::management::{self, Operation, PresetGeometry, Region};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::Launcher;
use crate::features::FeatureMode;

#[cfg(windows)]
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct GridSelection {
    pub(crate) anchor: [u8; 2],
    pub(crate) cursor: [u8; 2],
    pub(crate) extending: bool,
}

#[cfg(windows)]
impl GridSelection {
    pub(crate) fn select(&mut self, cell: [u8; 2]) {
        self.cursor = cell;
        if !self.extending {
            self.anchor = cell;
        }
        self.extending = !self.extending;
    }

    pub(crate) fn region(self) -> Region {
        let [ax, ay] = self.anchor;
        let [x, y] = self.cursor;
        Region::from_edges([
            ax.min(x) * 20,
            ay.min(y) * 30,
            (ax.max(x) + 1) * 20,
            (ay.max(y) + 1) * 30,
        ])
        .expect("bounded window grid coordinates")
    }
}

#[derive(Debug)]
pub(crate) enum EditorKind {
    Settings,
    Command(String),
    Preset(Option<String>),
    Layout(Option<String>, Vec<LayoutWindow>),
    #[cfg(windows)]
    Exact(management::Target, bool, [i32; 2]),
    #[cfg(windows)]
    Grid(management::Target, WorkArea, GridSelection),
}

#[derive(Debug)]
pub(crate) struct WindowEditor {
    pub(crate) kind: EditorKind,
    pub(crate) title: String,
    pub(crate) fields: Vec<(&'static str, TextEdit)>,
    pub(crate) toggles: Vec<(&'static str, bool)>,
    pub(crate) recording: bool,
    pub(crate) error: Option<String>,
    pub(crate) selected: usize,
}

impl WindowEditor {
    pub(crate) fn primary(&self) -> &'static str {
        match &self.kind {
            #[cfg(windows)]
            EditorKind::Grid(..) => "Apply Layout",
            #[cfg(windows)]
            EditorKind::Exact(_, true, _) => "Resize Window",
            #[cfg(windows)]
            EditorKind::Exact(_, false, _) => "Move Window",
            _ => "Save",
        }
    }

    pub(crate) fn deleting(&self) -> bool {
        matches!(
            self.kind,
            EditorKind::Preset(Some(_)) | EditorKind::Layout(Some(_), _)
        )
    }

    pub(crate) fn hotkey_field(&self) -> Option<usize> {
        self.fields
            .iter()
            .position(|(label, _)| *label == "Global shortcut")
    }

    pub(crate) fn toggle(&mut self, index: usize) {
        let Some((_, value)) = self.toggles.get_mut(index) else {
            return;
        };
        *value = !*value;
        if *value
            && matches!(self.kind, EditorKind::Settings)
            && matches!(index, 1 | 2)
            && let Some(other) = self.toggles.get_mut(3 - index)
        {
            other.1 = false;
        }
    }

    pub(crate) fn value(&self, index: usize) -> &str {
        self.fields
            .get(index)
            .map_or("", |(_, edit)| edit.text.as_str())
    }
}

#[derive(Debug, Clone)]
struct HotkeyIntent {
    id: String,
    chord: String,
    captured: Instant,
    #[cfg(windows)]
    target: Option<management::Target>,
    #[cfg(windows)]
    invocation: u64,
}

type IntentQueue = Arc<Mutex<VecDeque<HotkeyIntent>>>;

pub(crate) struct WindowConfig {
    pub(crate) settings: WindowSettings,
    revision: Option<u64>,
    loaded: bool,
    pub(crate) editor: Option<WindowEditor>,
    hotkeys: BTreeMap<String, (String, HotkeyRegistration)>,
    queue: IntentQueue,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    pub(crate) notice: Option<String>,
    pub(crate) window_field_focus: usize,
}

impl std::fmt::Debug for WindowConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WindowConfig")
            .field("loaded", &self.loaded)
            .field("editor", &self.editor.is_some())
            .field("hotkeys", &self.hotkeys.len())
            .finish()
    }
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            settings: WindowSettings::default(),
            revision: None,
            loaded: false,
            editor: None,
            hotkeys: BTreeMap::new(),
            queue: Arc::new(Mutex::new(VecDeque::new())),
            wake: None,
            notice: None,
            window_field_focus: 0,
        }
    }
}

type EditorSeed = (
    String,
    Vec<(&'static str, String)>,
    Vec<(&'static str, bool)>,
);

#[cfg(windows)]
fn outcome_result(outcome: ansa_platform_api::window::WindowOutcome) -> Result<(), String> {
    match outcome {
        ansa_platform_api::window::WindowOutcome::Applied => Ok(()),
        other => Err(other.to_string()),
    }
}

impl WindowConfig {
    fn prepare_hotkeys(
        &self,
        next: &WindowSettings,
    ) -> Result<BTreeMap<String, (String, HotkeyRegistration)>, String> {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut staged = BTreeMap::new();
        let mut chords = BTreeMap::new();
        for (id, preference) in &next.commands {
            if preference.disabled
                || preference.hotkey.is_empty()
                || (next.operation(id).is_none() && !next.layouts.contains_key(id))
            {
                continue;
            }
            let binding =
                HotkeyBinding::parse(&preference.hotkey).map_err(|error| error.to_string())?;
            let canonical = binding.canonical();
            if let Some(other) = chords.insert(canonical.clone(), id.clone())
                && &other != id
            {
                return Err(format!(
                    "{} is already assigned to a window command",
                    binding.display(ansa_platform_api::host_lifecycle::HostBackend::current())
                ));
            }
            if self
                .hotkeys
                .get(id)
                .is_some_and(|(key, _)| key == &canonical)
            {
                continue;
            }
            #[cfg(windows)]
            {
                let queue = self.queue.clone();
                let wake = self.wake.clone();
                let id_for_cb = id.clone();
                let chord_for_cb = canonical.clone();
                let registration = HotkeyRegistration::register_binding(binding, move |_event| {
                    let intent = HotkeyIntent {
                        id: id_for_cb.clone(),
                        chord: chord_for_cb.clone(),
                        captured: Instant::now(),
                        target: management::capture_foreground(),
                        invocation: 0,
                    };
                    if let Ok(mut queue) = queue.lock() {
                        if queue.len() >= 24 {
                            queue.pop_front();
                        }
                        queue.push_back(intent);
                    }
                    if let Some(wake) = &wake {
                        wake();
                    }
                })
                .map_err(|error| format!("{canonical}: {error}"))?;
                staged.insert(id.clone(), (canonical, registration));
            }
            #[cfg(not(windows))]
            {
                let _ = (&self.queue, &self.wake, &binding);
            }
        }
        Ok(staged)
    }

    fn install(
        &mut self,
        next: WindowSettings,
        staged: BTreeMap<String, (String, HotkeyRegistration)>,
    ) {
        self.hotkeys.retain(|id, (chord, _)| {
            next.commands
                .get(id)
                .is_some_and(|entry| !entry.disabled && &entry.hotkey == chord)
        });
        self.hotkeys.extend(staged);
        self.settings = next;
    }

    fn drain(&self) -> Vec<HotkeyIntent> {
        let mut out = Vec::new();
        if let Ok(mut queue) = self.queue.lock() {
            while let Some(intent) = queue.pop_front() {
                out.push(intent);
            }
        }
        out
    }
}

fn percent_text([l, t, r, b]: [u8; 4]) -> String {
    let percent = |value: u8| f32::from(value) * 100. / 120.;
    format!(
        "{:.2}, {:.2}, {:.2}, {:.2}",
        percent(l),
        percent(t),
        percent(r.saturating_sub(l)),
        percent(b.saturating_sub(t))
    )
}

fn preset_geometry(preset: &CustomCommand) -> String {
    if let Some(input) = &preset.input {
        return input.clone();
    }
    preset.pixels.map_or_else(
        || percent_text(preset.edges),
        |[x, y, w, h]| format!("{x}, {y}, {w}, {h} px"),
    )
}

fn rect_text([x, y, w, h]: [i32; 4]) -> String {
    format!("{x}, {y}, {w}, {h}")
}

pub(crate) fn parse_region(text: &str) -> Result<Region, String> {
    region_from_percent(percent_values(text)?)
}

fn percent_values(text: &str) -> Result<[f64; 4], String> {
    let values: Vec<f64> = text
        .split(',')
        .map(|value| value.trim().trim_end_matches('%').parse())
        .collect::<Result<_, _>>()
        .map_err(|_| "Enter four comma-separated numbers")?;
    values
        .try_into()
        .map_err(|_| "Enter X, Y, width and height".into())
}

fn region_from_percent(values: [f64; 4]) -> Result<Region, String> {
    let [x, y, w, h] = values;
    if !values
        .iter()
        .all(|v| v.is_finite() && *v >= 0. && *v <= 100.)
        || x + w > 100.01
        || y + h > 100.01
    {
        return Err("The rectangle must fit within the display (0–100%)".into());
    }
    let edge = |value: f64| (value * 1.2).round() as u8;
    Region::from_edges([edge(x), edge(y), edge(x + w), edge(y + h)])
        .ok_or_else(|| "Width and height must be greater than zero".into())
}

fn integers(text: &str) -> Result<[i32; 4], String> {
    text.split(',')
        .map(|value| value.trim().parse())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Enter four comma-separated integers".to_owned())?
        .try_into()
        .map_err(|_| "Enter four comma-separated integers".into())
}

pub(crate) fn parse_preset(text: &str, anchor: &str) -> Result<PresetGeometry, String> {
    let alignment = management::alignment(anchor).ok_or_else(|| {
        "Choose a valid anchor such as Top Left, Center or Bottom Right".to_owned()
    })?;
    if let Some(text) = text.strip_suffix("px") {
        let rect @ [x, y, w, h] = integers(text)?;
        if x.unsigned_abs() > 32767
            || y.unsigned_abs() > 32767
            || !(1..=32767).contains(&w)
            || !(1..=32767).contains(&h)
        {
            return Err("Use offsets and positive pixel dimensions within 32767 pixels".into());
        }
        Ok(PresetGeometry::Pixels {
            rect,
            anchor: alignment,
        })
    } else {
        let values = percent_values(text)?;
        let [x, y, w, h] = values;
        let left = (100. - w) * alignment[0].fraction() + x;
        let top = (100. - h) * alignment[1].fraction() + y;
        region_from_percent([left, top, w, h]).map(PresetGeometry::Region)
    }
}

pub(crate) fn parse_display(text: &str) -> Result<Option<WorkArea>, String> {
    if text.trim().is_empty() {
        return Ok(None);
    }
    let [x, y, w, h] = integers(text)?;
    if w < 1 || h < 1 {
        return Err("The display work area must have positive dimensions".into());
    }
    Ok(Some(WorkArea::new(x, y, w as u32, h as u32)))
}

fn layout_fields(entry: Option<&LayoutWindow>) -> [(&'static str, String); 4] {
    [
        (
            "Window title match (blank = any)",
            entry.map_or_else(String::new, |entry| entry.title.clone()),
        ),
        (
            "X, Y, width, height (%)",
            entry.map_or_else(String::new, |entry| percent_text(entry.edges)),
        ),
        (
            "Display work area (x, y, w, h)",
            entry.map_or_else(String::new, |entry| {
                format!(
                    "{}, {}, {}, {}",
                    entry.display[0], entry.display[1], entry.display[2], entry.display[3]
                )
            }),
        ),
        (
            "Launch executable if missing (optional)",
            entry
                .and_then(|entry| entry.launch.clone())
                .unwrap_or_default(),
        ),
    ]
}

fn command_preferences(
    alias: &str,
    hotkey: &str,
    enabled: bool,
    favorite: bool,
) -> Result<CommandPreferences, String> {
    let alias = alias.trim();
    if alias.chars().count() > 48 || alias.chars().any(char::is_control) {
        return Err("Use a search alias of 48 characters or fewer".into());
    }
    let hotkey = if hotkey.trim().is_empty() {
        String::new()
    } else {
        HotkeyBinding::parse(hotkey)
            .map_err(|error| error.to_string())?
            .canonical()
    };
    Ok(CommandPreferences {
        alias: alias.into(),
        hotkey,
        disabled: !enabled,
        favorite,
    })
}

#[cfg(windows)]
fn exact_operation(editor: &WindowEditor, resize: bool) -> Result<Operation, String> {
    let parse = |index: usize| {
        editor
            .value(index)
            .trim()
            .parse::<i32>()
            .map_err(|_| "Enter whole pixel values".to_owned())
    };
    let (a, b) = (parse(0)?, parse(1)?);
    if resize {
        if !(1..=32767).contains(&a) || !(1..=32767).contains(&b) {
            return Err("Enter positive dimensions of up to 32767 pixels".into());
        }
        Ok(Operation::Resize {
            width: a as u32,
            height: b as u32,
        })
    } else {
        Ok(Operation::Position { x: a, y: b })
    }
}

fn update_layout_entry(entries: &mut [LayoutWindow], editor: &WindowEditor) -> Result<(), String> {
    let Some(entry) = entries.get_mut(editor.selected) else {
        return Ok(());
    };
    entry.title = editor.value(3).trim().to_owned();
    entry.edges = parse_region(editor.value(4))?.edges();
    let display = integers(editor.value(5))?;
    if display[2] <= 0 || display[3] <= 0 {
        return Err("Display dimensions must be positive".into());
    }
    entry.display = display;
    let launch = editor.value(6).trim();
    if !launch.is_empty() {
        let path = std::path::Path::new(launch);
        if !path.is_absolute()
            || !path
                .extension()
                .is_some_and(|value| value.eq_ignore_ascii_case("exe"))
        {
            return Err("Enter an absolute .exe path or leave launch blank".into());
        }
    }
    entry.launch = (!launch.is_empty()).then(|| launch.to_owned());
    Ok(())
}

fn window_settings_from_editor(
    current: &WindowSettings,
    editor: &WindowEditor,
) -> Result<WindowSettings, String> {
    let mut next = current.clone();
    let value = |i: usize| editor.value(i).trim();
    let enabled = editor.toggles.first().is_some_and(|(_, value)| *value);
    if matches!(editor.kind, EditorKind::Settings) {
        for (i, gap) in next.gaps.iter_mut().enumerate() {
            *gap = value(i)
                .parse::<u16>()
                .ok()
                .filter(|gap| *gap <= 120)
                .ok_or_else(|| "Use gap values between 0 and 120 pixels".to_owned())?;
        }
        next.gaps_enabled = enabled;
        next.cycle_fractions = editor.toggles[1].1;
        next.cycle_displays = editor.toggles[2].1;
        next.scale_on_display = editor.toggles[3].1;
        let pair = |index: usize, lower: u16, upper: u16| -> Result<[u16; 2], String> {
            let (a, b) = value(index)
                .split_once(',')
                .ok_or_else(|| "Enter two comma-separated values".to_owned())?;
            let parse = |text: &str| {
                text.trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|v| (lower..=upper).contains(v))
                    .ok_or_else(|| format!("Enter values between {lower} and {upper}"))
            };
            Ok([parse(a)?, parse(b)?])
        };
        next.almost_maximize = Some(pair(4, 1, 100)?.map(|v| v as u8));
        next.reasonable_size = Some(pair(5, 1, 100)?.map(|v| v as u8));
        let [resize, movement] = pair(6, 0, 400)?;
        if resize == 0 {
            return Err("Resize step must be greater than zero".into());
        }
        next.resize_increment = Some(resize);
        next.movement_increment = movement;
        return Ok(next);
    }
    if let EditorKind::Command(id) = &editor.kind {
        let favorite = next.commands.get(id).is_some_and(|entry| entry.favorite);
        next.commands.insert(
            id.clone(),
            command_preferences(value(0), value(1), enabled, favorite)?,
        );
        return Ok(next);
    }
    let name = value(0);
    if name.is_empty() || name.chars().count() > 80 {
        return Err("Enter a name of 1–80 characters".into());
    }
    let id = match &editor.kind {
        EditorKind::Preset(id) => {
            let id = id.clone().unwrap_or_else(|| next.allocate_id("custom"));
            let geometry = parse_preset(value(3), value(4))?;
            let display = parse_display(value(5))?;
            #[cfg(windows)]
            if let Some(work) = display
                && !management::displays()
                    .map_err(|error| error.to_string())?
                    .iter()
                    .any(|display| display.work == work)
            {
                return Err("That display work area is not currently connected".into());
            }
            let use_gaps = editor.toggles[1].1;
            let operation = Operation::Preset {
                geometry,
                display,
                use_gaps,
            };
            next.presets.insert(
                id.clone(),
                CustomCommand {
                    name: name.into(),
                    edges: operation.preview().expect("presets have geometry").edges(),
                    pixels: match geometry {
                        PresetGeometry::Pixels { rect, .. } => Some(rect),
                        _ => None,
                    },
                    input: Some(value(3).into()),
                    anchor: value(4).into(),
                    display: display
                        .map(|work| [work.x, work.y, work.width as i32, work.height as i32]),
                    ignore_gaps: !use_gaps,
                },
            );
            id
        }
        EditorKind::Layout(id, entries) => {
            let id = id.clone().unwrap_or_else(|| next.allocate_id("layout"));
            let mut entries = entries.clone();
            update_layout_entry(&mut entries, editor)?;
            if entries.is_empty() {
                return Err("A layout needs at least one window".into());
            }
            next.layouts.insert(
                id.clone(),
                SavedLayout {
                    name: name.into(),
                    windows: entries,
                },
            );
            id
        }
        _ => unreachable!(),
    };
    let favorite = next.commands.get(&id).is_some_and(|entry| entry.favorite);
    next.commands.insert(
        id,
        command_preferences(value(1), value(2), enabled, favorite)?,
    );
    Ok(next)
}

impl Launcher {
    pub(crate) fn load_window_settings(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.window.wake = Some(Arc::new(wake));
        if self.window.loaded {
            return;
        }
        let Some(driver) = self.driver.as_ref() else {
            return;
        };
        self.window.loaded = true;
        match WindowSettings::load(driver) {
            Ok((settings, revision)) => {
                self.window.revision = revision;
                #[cfg(windows)]
                let mut staged: BTreeMap<String, (String, HotkeyRegistration)> = BTreeMap::new();
                #[cfg_attr(not(windows), allow(unused_mut))]
                let mut failure: Option<String> = None;
                #[cfg(windows)]
                for (id, entry) in &settings.commands {
                    if entry.disabled
                        || entry.hotkey.is_empty()
                        || (settings.operation(id).is_none() && !settings.layouts.contains_key(id))
                    {
                        continue;
                    }
                    let result = HotkeyBinding::parse(&entry.hotkey)
                        .map_err(|error| error.to_string())
                        .and_then(|binding| {
                            let queue = self.window.queue.clone();
                            let wake = self.window.wake.clone();
                            let id_for_cb = id.clone();
                            let chord = binding.canonical();
                            HotkeyRegistration::register_binding(binding, move |_event| {
                                let intent = HotkeyIntent {
                                    id: id_for_cb.clone(),
                                    chord: chord.clone(),
                                    captured: Instant::now(),
                                    target: management::capture_foreground(),
                                    invocation: 0,
                                };
                                if let Ok(mut queue) = queue.lock() {
                                    if queue.len() >= 24 {
                                        queue.pop_front();
                                    }
                                    queue.push_back(intent);
                                }
                                if let Some(wake) = &wake {
                                    wake();
                                }
                            })
                            .map_err(|error| error.to_string())
                            .map(|registration| (binding.canonical(), registration))
                        });
                    match result {
                        Ok(binding) => {
                            staged.insert(id.clone(), binding);
                        }
                        Err(error) => failure = Some(error),
                    }
                }
                #[cfg(not(windows))]
                let staged: BTreeMap<String, (String, HotkeyRegistration)> = {
                    let _ = (&self.window.queue, &self.window.wake, &failure);
                    BTreeMap::new()
                };
                self.window.install(settings, staged);
                let legacy: Vec<String> = self
                    .window
                    .settings
                    .commands
                    .iter()
                    .filter_map(|(id, preference)| {
                        preference
                            .favorite
                            .then(|| {
                                ansa_domain::CommandId::from_parts("window", id)
                                    .ok()
                                    .map(|id| id.to_string())
                            })
                            .flatten()
                    })
                    .collect();
                self.migrate_window_favorites(legacy);
                if let Some(error) = failure {
                    self.window.notice = Some(format!("Window hotkey unavailable: {error}"));
                }
            }
            Err(error) => self.window.notice = Some(error),
        }
        self.update_window_catalog();
    }

    fn migrate_window_favorites(&mut self, legacy: Vec<String>) {
        if legacy.is_empty() {
            return;
        }
        let mut changed = false;
        for id in legacy {
            if !self.home.history.favorites.contains(&id)
                && self
                    .engine
                    .catalog()
                    .iter()
                    .any(|command| command.id.as_str() == id)
            {
                self.home.history.favorites.push(id);
                changed = true;
            }
        }
        if changed {
            self.persist_history();
        }
    }

    pub(crate) fn update_window_catalog(&mut self) {
        let Some(FeatureMode::Windows(mode)) = self.local.mode.as_mut() else {
            return;
        };
        if !mode.catalog {
            return;
        }
        #[cfg(windows)]
        {
            let usage = |id: &str| {
                self.home
                    .history
                    .usage
                    .get(&format!("window:{id}"))
                    .map_or(0, |entry| entry.count)
            };
            let usage_map: BTreeMap<String, u32> = self
                .home
                .history
                .usage
                .iter()
                .filter_map(|(key, entry)| {
                    key.strip_prefix("window:")
                        .map(|id| (id.to_owned(), entry.count))
                })
                .collect();
            let _ = usage;
            mode.configure_catalog(&self.window.settings, |id| {
                usage_map.get(id).copied().unwrap_or(0)
            });
        }
        #[cfg(target_os = "macos")]
        {
            let ids = management::macos_command_ids().unwrap_or_default();
            mode.configure_unix_catalog(&ids, &self.window.settings);
        }
        #[cfg(target_os = "linux")]
        {
            let ids = management::x11_command_ids().unwrap_or_default();
            mode.configure_unix_catalog(&ids, &self.window.settings);
        }
    }

    fn persist_history(&mut self) {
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
    }

    pub(crate) fn window_command_preview(&self, id: &str) -> Option<Operation> {
        self.window
            .settings
            .operation(id)
            .or_else(|| management::command(id).map(|definition| definition.operation))
    }

    pub(crate) fn open_window_editor(&mut self, kind: EditorKind, tx: &mut Tx) {
        let settings = &self.window.settings;
        let preference = |id: Option<&str>| {
            id.and_then(|id| settings.commands.get(id))
                .cloned()
                .unwrap_or_default()
        };
        let (title, fields, toggles): EditorSeed = match &kind {
            EditorKind::Settings => {
                let [h, v, screen_h, screen_v] = settings.gaps;
                let [aw, ah] = settings.almost_maximize.unwrap_or([90, 90]);
                let [rw, rh] = settings.reasonable_size.unwrap_or([70, 70]);
                let resize = settings.resize_increment.unwrap_or(80);
                let movement = settings.movement_increment;
                (
                    "Window Management Settings".into(),
                    vec![
                        ("Horizontal window gap (px)", h.to_string()),
                        ("Vertical window gap (px)", v.to_string()),
                        ("Horizontal screen gap (px)", screen_h.to_string()),
                        ("Vertical screen gap (px)", screen_v.to_string()),
                        ("Almost Maximize width, height (%)", format!("{aw}, {ah}")),
                        ("Reasonable Size width, height (%)", format!("{rw}, {rh}")),
                        (
                            "Resize step, move step (px; 0 move = edge)",
                            format!("{resize}, {movement}"),
                        ),
                    ],
                    vec![
                        ("Enable gaps", settings.gaps_enabled),
                        ("Cycle Left / Right Half", settings.cycle_fractions),
                        ("Cycle through displays", settings.cycle_displays),
                        ("Scale on target display", settings.scale_on_display),
                    ],
                )
            }
            EditorKind::Command(id) => {
                let prefs = preference(Some(id));
                let title =
                    management::command(id).map_or("Window command", |definition| definition.title);
                (
                    title.into(),
                    vec![
                        ("Search alias", prefs.alias),
                        ("Global shortcut", prefs.hotkey),
                    ],
                    vec![("Enabled", !prefs.disabled)],
                )
            }
            EditorKind::Preset(id) => {
                let prefs = preference(id.as_deref());
                let preset = id.as_ref().and_then(|id| settings.presets.get(id));
                let geometry = preset.map_or_else(|| "0, 0, 50, 100".into(), preset_geometry);
                (
                    if id.is_some() {
                        "Edit Window Command"
                    } else {
                        "Create Window Command"
                    }
                    .into(),
                    vec![
                        (
                            "Name",
                            preset.map_or_else(String::new, |value| value.name.clone()),
                        ),
                        ("Search alias", prefs.alias),
                        ("Global shortcut", prefs.hotkey),
                        ("X/Y offset, width, height (% or px)", geometry),
                        (
                            "Anchor (e.g. Top Left, Center, Bottom Right)",
                            preset.map_or_else(
                                || "Top Left".to_owned(),
                                |value| value.anchor.clone(),
                            ),
                        ),
                        (
                            "Display work area (blank = target display)",
                            preset
                                .and_then(|value| value.display)
                                .map_or_else(String::new, rect_text),
                        ),
                    ],
                    vec![
                        ("Enabled", !prefs.disabled),
                        (
                            "Use window and screen gaps",
                            preset.is_none_or(|value| !value.ignore_gaps),
                        ),
                    ],
                )
            }
            EditorKind::Layout(id, entries) => {
                let prefs = preference(id.as_deref());
                let name = id
                    .as_ref()
                    .and_then(|id| settings.layouts.get(id))
                    .map_or_else(String::new, |value| value.name.clone());
                let mut fields = vec![
                    ("Layout name", name),
                    ("Search alias", prefs.alias),
                    ("Global shortcut", prefs.hotkey),
                ];
                fields.extend(layout_fields(entries.first()));
                (
                    "Edit Window Layout".into(),
                    fields,
                    vec![("Enabled", !prefs.disabled)],
                )
            }
            #[cfg(windows)]
            EditorKind::Exact(_, resize, [a, b]) => {
                let (title, fields) = if *resize {
                    ("Resize Window", ["Width (px)", "Height (px)"])
                } else {
                    (
                        "Move Window",
                        ["X from work-area edge (px)", "Y from work-area edge (px)"],
                    )
                };
                (
                    title.into(),
                    vec![(fields[0], a.to_string()), (fields[1], b.to_string())],
                    Vec::new(),
                )
            }
            #[cfg(windows)]
            EditorKind::Grid(_, work, grid) => (
                format!(
                    "Window Grid · {} × {} at {}, {}",
                    work.width, work.height, work.x, work.y
                ),
                vec![(
                    "X, Y, width, height (%)",
                    percent_text(grid.region().edges()),
                )],
                Vec::new(),
            ),
        };
        self.local.window_menu = None;
        self.window.window_field_focus = 0;
        let fields = fields
            .into_iter()
            .map(|(label, value)| (label, TextEdit::new(value)))
            .collect();
        self.window.editor = Some(WindowEditor {
            kind,
            title,
            fields,
            toggles,
            recording: false,
            error: None,
            selected: 0,
        });
        tx.focus("window-field-0", false);
    }

    pub(crate) fn window_editor_tab(&mut self, forward: bool, tx: &mut Tx) -> bool {
        let Some(editor) = self.window.editor.as_ref() else {
            return false;
        };
        let len = editor.fields.len();
        if len == 0 {
            return true;
        }
        let next = if forward { 1 % len } else { len - 1 };
        // Determine the focused field from the caller-independent order stored
        // in the editor's last focused index.
        let current = self.window.window_field_focus.min(len - 1);
        let next = (current + next) % len;
        self.window.window_field_focus = next;
        tx.focus(format!("window-field-{next}"), false);
        true
    }

    pub(crate) fn window_set_field(&mut self, index: usize, value: String) {
        if let Some(editor) = self.window.editor.as_mut()
            && let Some((_, field)) = editor.fields.get_mut(index)
        {
            field.replace_text(value);
            editor.error = None;
        }
    }

    pub(crate) fn window_toggle(&mut self, index: usize) {
        if let Some(editor) = self.window.editor.as_mut() {
            editor.toggle(index);
            editor.error = None;
        }
    }

    pub(crate) fn window_reset_defaults(&mut self) {
        if let Some(editor) = self.window.editor.as_mut()
            && matches!(editor.kind, EditorKind::Settings)
        {
            for ((_, field), default) in editor
                .fields
                .iter_mut()
                .zip(["0", "0", "0", "0", "90, 90", "70, 70", "80, 0"])
            {
                field.replace_text(default);
            }
            for (_, value) in &mut editor.toggles {
                *value = false;
            }
            editor.error = None;
        }
    }

    #[cfg(windows)]
    pub(crate) fn window_select_grid_cell(&mut self, cell: [u8; 2], tx: &mut Tx) {
        let value = {
            let Some(editor) = self.window.editor.as_mut() else {
                return;
            };
            let EditorKind::Grid(_, _, grid) = &mut editor.kind else {
                return;
            };
            grid.select(cell);
            let value = percent_text(grid.region().edges());
            if let Some((_, field)) = editor.fields.first_mut() {
                field.replace_text(value.clone());
            }
            editor.error = None;
            value
        };
        let _ = value;
        self.window.window_field_focus = 0;
        tx.focus("window-field-0", false);
    }

    pub(crate) fn window_select_layout_row(&mut self, index: usize, tx: &mut Tx) {
        let fields = {
            let Some(editor) = self.window.editor.as_ref() else {
                return;
            };
            let EditorKind::Layout(_, entries) = &editor.kind else {
                return;
            };
            if index >= entries.len() {
                return;
            }
            layout_fields(entries.get(index))
        };
        let Some(editor) = self.window.editor.as_mut() else {
            return;
        };
        editor.selected = index;
        for (offset, (_, value)) in fields.into_iter().enumerate() {
            if let Some((_, field)) = editor.fields.get_mut(3 + offset) {
                field.replace_text(value);
            }
        }
        editor.error = None;
        self.window.window_field_focus = 0;
        tx.focus("window-field-0", false);
    }

    pub(crate) fn window_add_layout_windows(&mut self) {
        #[cfg(windows)]
        let captured = window_settings::capture_layout();
        #[cfg(not(windows))]
        let captured = window_settings::capture_unix_layout();
        let Ok(entries) = captured else {
            return;
        };
        let Some(editor) = self.window.editor.as_mut() else {
            return;
        };
        let EditorKind::Layout(_, existing) = &mut editor.kind else {
            return;
        };
        for entry in entries {
            if existing.len() >= 32 {
                break;
            }
            if existing.iter().any(|current| {
                current.app.eq_ignore_ascii_case(&entry.app)
                    && current.title.eq_ignore_ascii_case(&entry.title)
            }) {
                continue;
            }
            existing.push(entry);
        }
        editor.error = None;
    }

    pub(crate) fn window_remove_layout_row(&mut self, tx: &mut Tx) {
        let mut selected = 0;
        if let Some(editor) = self.window.editor.as_mut() {
            let EditorKind::Layout(_, entries) = &mut editor.kind else {
                return;
            };
            if entries.is_empty() {
                return;
            }
            let index = editor.selected.min(entries.len() - 1);
            entries.remove(index);
            selected = index.min(entries.len().saturating_sub(1));
        }
        self.window_select_layout_row(selected, tx);
    }

    pub(crate) fn window_record_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(editor) = self.window.editor.as_ref() else {
            return false;
        };
        if !editor.recording {
            return false;
        }
        if ev.key == Key::Escape {
            if let Some(editor) = self.window.editor.as_mut() {
                editor.recording = false;
            }
            return true;
        }
        let key = match &ev.key {
            Key::Text(text) if text == " " => "Space".to_owned(),
            Key::Text(text) if text.chars().count() == 1 => text.to_ascii_uppercase(),
            Key::Command(' ') => "Space".to_owned(),
            Key::Command(ch) => ch.to_ascii_uppercase().to_string(),
            Key::Function(n) => format!("F{n}"),
            Key::Left => "Left".to_owned(),
            Key::Right => "Right".to_owned(),
            Key::Up => "Up".to_owned(),
            Key::Down => "Down".to_owned(),
            Key::Tab => "Tab".to_owned(),
            Key::Enter => "Enter".to_owned(),
            Key::Backspace => "Backspace".to_owned(),
            Key::Delete => "Delete".to_owned(),
            Key::Home => "Home".to_owned(),
            Key::End => "End".to_owned(),
            Key::PageUp => "PageUp".to_owned(),
            Key::PageDown => "PageDown".to_owned(),
            _ => return true,
        };
        let mut parts = Vec::new();
        if ev.mods.ctrl || (ev.mods.cmd && !cfg!(target_os = "macos")) {
            parts.push("Ctrl");
        }
        if ev.mods.alt {
            parts.push("Alt");
        }
        if ev.mods.shift {
            parts.push("Shift");
        }
        if ev.mods.logo || (ev.mods.cmd && cfg!(target_os = "macos")) {
            parts.push("Super");
        }
        parts.push(&key);
        if parts.len() < 2 {
            return true;
        }
        let text = parts.join("+");
        if let Ok(binding) = HotkeyBinding::parse(&text) {
            let Some(editor) = self.window.editor.as_mut() else {
                return true;
            };
            if let Some(index) = editor.hotkey_field()
                && let Some((_, field)) = editor.fields.get_mut(index)
            {
                field.replace_text(binding.canonical());
            }
            editor.recording = false;
            editor.error = None;
            if let Some(index) = editor.hotkey_field() {
                self.window.window_field_focus = index;
                tx.focus(format!("window-field-{index}"), false);
            }
        }
        true
    }

    pub(crate) fn close_window_editor(&mut self, tx: &mut Tx) {
        if let Some(editor) = self.window.editor.as_mut()
            && editor.recording
        {
            editor.recording = false;
            return;
        }
        self.window.editor = None;
        tx.focus("feature-search", false);
    }

    pub(crate) fn save_window_editor(&mut self, tx: &mut Tx) -> bool {
        let Some(editor) = self.window.editor.as_ref() else {
            return false;
        };
        if editor.recording {
            return true;
        }
        #[cfg(windows)]
        {
            let operation = match &editor.kind {
                EditorKind::Exact(target, resize, _) => {
                    Some((target.clone(), exact_operation(editor, *resize)))
                }
                EditorKind::Grid(target, work, _) => Some((
                    target.clone(),
                    parse_region(editor.value(0).trim()).map(|region| Operation::TileOnDisplay {
                        region,
                        work: *work,
                        maximize: false,
                    }),
                )),
                _ => None,
            };
            if let Some((target, result)) = operation {
                match result {
                    Ok(operation) => {
                        self.window.editor = None;
                        self.run_management_operation(Some(target), operation);
                    }
                    Err(error) => {
                        if let Some(editor) = self.window.editor.as_mut() {
                            editor.error = Some(error);
                        }
                    }
                }
                return true;
            }
        }
        let result = window_settings_from_editor(&self.window.settings, editor)
            .and_then(|next| self.commit_window_settings(next));
        match result {
            Ok(()) => {
                self.window.editor = None;
                self.window.notice = Some("Window settings saved.".to_owned());
                self.local.notice = Some("Window settings saved.".to_owned());
                self.update_window_catalog();
                self.rebuild_feature_providers();
                self.resync_search();
                tx.focus("feature-search", false);
            }
            Err(error) => {
                if let Some(editor) = self.window.editor.as_mut() {
                    editor.error = Some(error);
                }
            }
        }
        true
    }

    fn commit_window_settings(&mut self, next: WindowSettings) -> Result<(), String> {
        let driver = self
            .driver
            .as_ref()
            .ok_or_else(|| "Window settings storage is unavailable".to_owned())?;
        let staged = self.window.prepare_hotkeys(&next)?;
        let revision = next.save(driver, self.window.revision)?;
        self.window.revision = Some(revision);
        self.window.install(next, staged);
        Ok(())
    }

    pub(crate) fn delete_window_definition(&mut self, tx: &mut Tx) {
        let Some(editor) = self.window.editor.as_ref() else {
            return;
        };
        let id = match &editor.kind {
            EditorKind::Preset(Some(id)) | EditorKind::Layout(Some(id), _) => id.clone(),
            _ => return,
        };
        let mut next = self.window.settings.clone();
        next.presets.remove(&id);
        next.layouts.remove(&id);
        next.commands.remove(&id);
        match self.commit_window_settings(next) {
            Ok(()) => {
                self.window.editor = None;
                self.local.notice = Some("Window definition deleted.".to_owned());
                self.update_window_catalog();
                self.rebuild_feature_providers();
                self.resync_search();
                tx.focus("feature-search", false);
            }
            Err(error) => {
                if let Some(editor) = self.window.editor.as_mut() {
                    editor.error = Some(error);
                }
            }
        }
    }

    pub(crate) fn configure_window_command(&mut self, id: &str, tx: &mut Tx) {
        let kind = if self.window.settings.presets.contains_key(id) {
            EditorKind::Preset(Some(id.to_owned()))
        } else if let Some(layout) = self.window.settings.layouts.get(id) {
            EditorKind::Layout(Some(id.to_owned()), layout.windows.clone())
        } else {
            EditorKind::Command(id.to_owned())
        };
        self.open_window_editor(kind, tx);
    }

    pub(crate) fn duplicate_window_command(&mut self, id: &str, tx: &mut Tx) {
        let settings = self.window.settings.clone();
        if let Some(preset) = settings.presets.get(id).cloned() {
            let prefs = settings.commands.get(id).cloned().unwrap_or_default();
            self.open_window_editor(EditorKind::Preset(None), tx);
            let values = [
                format!("{} Copy", preset.name),
                prefs.alias,
                prefs.hotkey,
                preset_geometry(&preset),
                preset.anchor.clone(),
                preset.display.map(rect_text).unwrap_or_default(),
            ];
            if let Some(editor) = self.window.editor.as_mut() {
                for (index, value) in values.into_iter().enumerate() {
                    if let Some((_, field)) = editor.fields.get_mut(index) {
                        field.replace_text(value);
                    }
                }
                if let Some((_, use_gaps)) = editor.toggles.get_mut(1) {
                    *use_gaps = !preset.ignore_gaps;
                }
            }
            return;
        }
        if let Some(layout) = settings.layouts.get(id).cloned() {
            let prefs = settings.commands.get(id).cloned().unwrap_or_default();
            self.open_window_editor(EditorKind::Layout(None, layout.windows), tx);
            if let Some(editor) = self.window.editor.as_mut() {
                for (index, value) in [format!("{} Copy", layout.name), prefs.alias, prefs.hotkey]
                    .into_iter()
                    .enumerate()
                {
                    if let Some((_, field)) = editor.fields.get_mut(index) {
                        field.replace_text(value);
                    }
                }
            }
            return;
        }
        if let Some(definition) = management::command(id)
            && let Some(region) = definition.operation.preview()
        {
            self.open_window_editor(EditorKind::Preset(None), tx);
            if let Some(editor) = self.window.editor.as_mut() {
                for (index, value) in [
                    format!("{} Copy", definition.title),
                    definition.alias.to_owned(),
                    String::new(),
                    percent_text(region.edges()),
                    "Center".to_owned(),
                    String::new(),
                ]
                .into_iter()
                .enumerate()
                {
                    if let Some((_, field)) = editor.fields.get_mut(index) {
                        field.replace_text(value);
                    }
                }
            }
            return;
        }
        self.local.notice = Some("This window command cannot be duplicated.".to_owned());
    }

    pub(crate) fn toggle_window_favorite(&mut self, id: &str) {
        let mut next = self.window.settings.clone();
        let entry = next.commands.entry(id.to_owned()).or_default();
        entry.favorite = !entry.favorite;
        if let Err(error) = self.commit_window_settings(next) {
            self.local.notice = Some(error);
            return;
        }
        self.update_window_catalog();
        self.rebuild_feature_providers();
        self.resync_search();
    }

    pub(crate) fn capture_window_layout(&mut self, _tx: &mut Tx) {
        let handle = self.handle.clone();
        let wake = self.window.wake.clone();
        #[cfg(windows)]
        let driver_available = self.driver.is_some();
        #[cfg(not(windows))]
        let driver_available = self.driver.is_some();
        if !driver_available {
            self.local.notice = Some("Window settings storage is unavailable.".to_owned());
            return;
        }
        self.local.notice = Some("Capturing current window layout…".to_owned());
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = window_settings::capture_layout();
            #[cfg(not(windows))]
            let result = window_settings::capture_unix_layout();
            handle.update(move |launcher, tx| match result {
                Ok(entries) if !entries.is_empty() => {
                    launcher.open_window_editor(EditorKind::Layout(None, entries), tx);
                }
                Ok(_) => {
                    launcher.local.notice = Some("No eligible windows to capture.".to_owned());
                }
                Err(error) => launcher.local.notice = Some(error),
            });
            if let Some(wake) = wake {
                wake();
            }
        });
    }

    pub(crate) fn apply_saved_layout(&mut self, id: &str, layout: SavedLayout, tx: &mut Tx) {
        self.dismiss(true);
        let handle = self.handle.clone();
        let command = ansa_domain::CommandId::from_parts("window", id).ok();
        let wake = self.window.wake.clone();
        let _ = tx;
        std::thread::spawn(move || {
            #[cfg(windows)]
            let result = window_settings::apply_layout(&layout);
            #[cfg(not(windows))]
            let result = window_settings::apply_unix_layout(&layout);
            handle.update(move |launcher, _tx| match result {
                Ok(()) => {
                    if let Some(id) = command.as_ref() {
                        launcher.record_use(id);
                    }
                }
                Err(message) => {
                    if launcher.visible {
                        launcher.local.notice = Some(message);
                    } else {
                        launcher.status = message;
                    }
                }
            });
            if let Some(wake) = wake {
                wake();
            }
        });
    }

    pub(crate) fn execute_window_command(&mut self, id: &str, tx: &mut Tx) {
        match id {
            "settings" => self.open_window_editor(EditorKind::Settings, tx),
            "new-preset" => self.open_window_editor(EditorKind::Preset(None), tx),
            "presets" => {
                self.local.notice = None;
                self.feature_edit = TextEdit::new("Custom Commands");
                if let Some(FeatureMode::Windows(mode)) = self.local.mode.as_mut() {
                    mode.apply_query("Custom Commands");
                }
            }
            "layouts" => {
                self.local.notice = None;
                self.feature_edit = TextEdit::new("Saved Layouts");
                if let Some(FeatureMode::Windows(mode)) = self.local.mode.as_mut() {
                    mode.apply_query("Saved Layouts");
                }
            }
            "capture-layout" => self.capture_window_layout(tx),
            "new-layout" => self.open_window_editor(EditorKind::Layout(None, Vec::new()), tx),
            #[cfg(windows)]
            "move-exact" | "resize-exact" | "window-grid" => {
                let Some(target) = management::capture_foreground() else {
                    self.local.notice = Some("No eligible target window.".to_owned());
                    return;
                };
                match management::capture_placement(&target) {
                    Ok((frame, work, _)) => {
                        let kind = if id == "resize-exact" {
                            EditorKind::Exact(
                                target,
                                true,
                                [frame.width as i32, frame.height as i32],
                            )
                        } else if id == "move-exact" {
                            EditorKind::Exact(target, false, [frame.x - work.x, frame.y - work.y])
                        } else {
                            EditorKind::Grid(target, work, GridSelection::default())
                        };
                        self.open_window_editor(kind, tx);
                    }
                    Err(error) => self.local.notice = Some(error.to_string()),
                }
            }
            "choose-display" => {
                self.local.notice =
                    Some("Choose a display through a window's action panel.".to_owned())
            }
            _ => {
                let settings = &self.window.settings;
                if settings
                    .commands
                    .get(id)
                    .is_some_and(|prefs| prefs.disabled)
                {
                    self.local.notice = Some("This window command is disabled.".to_owned());
                    return;
                }
                if let Some(layout) = settings.layouts.get(id).cloned() {
                    self.apply_saved_layout(id, layout, tx);
                } else if let Some(operation) = self.window_command_preview(id) {
                    #[cfg(windows)]
                    {
                        let target = self.local.window_target.clone();
                        self.run_management_operation(target, operation);
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = operation;
                        self.local.notice =
                            Some("Window command requires a live target window.".to_owned());
                    }
                } else {
                    self.local.notice = Some("Window command is unavailable.".to_owned());
                }
            }
        }
    }

    #[cfg(windows)]
    pub(crate) fn run_management_operation(
        &mut self,
        target: Option<management::Target>,
        operation: Operation,
    ) {
        let Some(target) = target else {
            self.local.notice = Some("No eligible target window.".to_owned());
            return;
        };
        match management::apply(
            &target,
            operation,
            self.window.settings.placement_preferences(),
        ) {
            Ok(outcome) => {
                let label = outcome.label().to_owned();
                match outcome_result(outcome) {
                    Ok(()) => {
                        self.status = format!("{}: {}", operation.primary(), label);
                        self.dismiss(true);
                    }
                    Err(error) => self.local.notice = Some(error),
                }
            }
            Err(error) => self.local.notice = Some(error.to_string()),
        }
    }

    #[cfg(not(windows))]
    pub(crate) fn run_management_operation(&mut self, _target: Option<()>, _operation: Operation) {
        self.local.notice = Some("Window commands are unavailable on this platform.".to_owned());
    }

    pub(crate) fn poll_window_hotkeys(&mut self) -> bool {
        let intents = self.window.drain();
        if intents.is_empty() {
            return false;
        }
        let mut changed = false;
        for intent in intents {
            if intent.captured.elapsed() > std::time::Duration::from_secs(2) {
                self.window.notice =
                    Some("A queued window shortcut expired. Try again.".to_owned());
                changed = true;
                continue;
            }
            if !self
                .window
                .settings
                .commands
                .get(&intent.id)
                .is_some_and(|entry| !entry.disabled && entry.hotkey == intent.chord)
            {
                continue;
            }
            if let Some(layout) = self.window.settings.layouts.get(&intent.id).cloned() {
                self.apply_saved_layout(&intent.id, layout, &mut Tx::default());
                changed = true;
                continue;
            }
            #[cfg(windows)]
            if let Some(operation) = self.window.settings.operation(&intent.id) {
                let _ = intent.invocation;
                if let Some(target) = intent.target {
                    match management::apply(
                        &target,
                        operation,
                        self.window.settings.placement_preferences(),
                    ) {
                        Ok(outcome) => {
                            if let Err(error) = outcome_result(outcome) {
                                self.window.notice = Some(error);
                            }
                        }
                        Err(error) => self.window.notice = Some(error.to_string()),
                    }
                }
                changed = true;
            }
        }
        changed
    }
}
