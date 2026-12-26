//! Application state, startup, polling and window lifecycle for the Rune shell.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use ansa_core::{Engine, action_panel::ActionPanel};
use ansa_domain::{Command, CommandId};
use ansa_platform_api::AppEntry;
use ansa_storage::{SettingKey, SettingValue, Theme as StoredTheme, WindowMode};
use rune::{AppHandle, TextEdit, Tx, WindowHandle, WindowOptions};
use sha2::{Digest, Sha256};

use crate::features::{FeatureKind, LocalFeatures};
use crate::home::{self, Home, PreferenceControl, Presentation};
use crate::hotkeys::{Hotkeys, ShortcutKind};
use crate::settings::{DeeplinkHandlerState, SettingsState, settings_spec};
use crate::setup::SetupState;
use crate::theme::{self, Theme, WIDTH};
use crate::{daily, demo, smoke};

const MAX_PENDING_DEEPLINKS: usize = 16;
const BASE_INSTANCE_ID: &str = "dev.ansa.launcher";

/// A command-link request received through `on_open_url`, in arrival order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeeplinkRequest {
    Command(CommandId),
    Invalid(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DeeplinkConfirmFocus {
    Run,
    Cancel,
}

/// The modal confirmation shown for an external `ansa:` command link.
#[derive(Clone, Debug)]
pub(crate) struct DeeplinkConfirm {
    pub(crate) command_id: Option<CommandId>,
    pub(crate) title: String,
    pub(crate) detail: String,
    pub(crate) url: Option<String>,
    pub(crate) runnable: bool,
    pub(crate) focus: DeeplinkConfirmFocus,
}

pub(crate) struct Launcher {
    pub(crate) handle: AppHandle<Launcher>,
    pub(crate) settings_window: Option<WindowHandle>,
    pub(crate) settings_open: bool,
    pub(crate) settings: SettingsState,
    pub(crate) engine: Engine,
    pub(crate) registry: ansa_alpha::FeatureRegistry,
    pub(crate) query: TextEdit,
    pub(crate) feature_edit: TextEdit,
    pub(crate) action_edit: TextEdit,
    pub(crate) alias_edit: TextEdit,
    pub(crate) home: Home,
    pub(crate) home_selected: usize,
    pub(crate) local: LocalFeatures,
    pub(crate) extensions: ansa_extensions::ExtensionHost,
    pub(crate) ai: crate::ai::AiState,
    pub(crate) driver: Option<ansa_alpha::DailyDriver>,
    pub(crate) data_dir: PathBuf,
    pub(crate) storage_error: Option<String>,
    pub(crate) status: String,
    pub(crate) detail: Option<String>,
    pub(crate) light: bool,
    pub(crate) glass: bool,
    pub(crate) visible: bool,
    pub(crate) demo: bool,
    pub(crate) demo_taskbar_window: bool,
    pub(crate) demo_shadow_disabled: bool,
    pub(crate) setup: Option<SetupState>,
    pub(crate) panel: Option<ActionPanel>,
    pub(crate) pending_deeplinks: VecDeque<DeeplinkRequest>,
    pub(crate) deeplink_confirm: Option<DeeplinkConfirm>,
    pub(crate) deeplink_status_seq: u64,
    pub(crate) emoji_query: Option<String>,
    pub(crate) emoji_results: Vec<ansa_alpha::EmojiHit>,
    pub(crate) emoji_selected: usize,
    pub(crate) emoji_error: Option<String>,
    pub(crate) hotkeys: Hotkeys,
    pub(crate) native_entries: Vec<AppEntry>,
    pub(crate) icon_sources: BTreeMap<CommandId, String>,
    pub(crate) catalog_skipped: Vec<ansa_alpha::SkippedQuicklink>,
    pub(crate) catalog_warning: Option<String>,
    pub(crate) persisted_settings: Option<daily::PersistedSettings>,
    pub(crate) suppress_focus_dismiss: bool,
    pub(crate) requested_height: f32,
    pub(crate) shrink_deadline: Option<Instant>,
    pub(crate) opaque_glass: bool,
    pub(crate) last_power_check: Instant,
    pub(crate) pending_initial_focus: bool,
    pub(crate) startup_focus_attempts: u8,
    pub(crate) startup_smoke: bool,
    pub(crate) interaction_smoke: bool,
    pub(crate) smoke_frames: u32,
    pub(crate) a11y_fixture: bool,
    pub(crate) last_clipboard_poll: Instant,
    pub(crate) last_script_poll: Instant,
    pub(crate) settings_closed_at: Option<Instant>,
    pub(crate) main_window: Arc<Mutex<Option<WindowHandle>>>,
    pub(crate) confetti_overlays: Vec<(
        rune::DisplayTarget,
        rune::OverlayHandle<crate::confetti::ConfettiState>,
    )>,
    pub(crate) confetti_fires: u64,
    pub(crate) window: crate::window_editor::WindowConfig,
    pub(crate) icon_pixels: Arc<Mutex<HashMap<String, Option<Arc<rune::Pixels>>>>>,
    pub(crate) icon_pending: Arc<Mutex<HashSet<String>>>,
    pub(crate) spotify_login: Option<u64>,
    pub(crate) next_spotify_login: u64,
    pub(crate) camera_dialog: Option<crate::views::camera::CameraDialogRequest>,
    pub(crate) next_camera_dialog_id: u64,
}

/// Inputs resolved from the command line before the window exists.
pub(crate) struct LaunchArgs {
    pub(crate) data_dir: PathBuf,
    pub(crate) data_dir_overridden: bool,
    pub(crate) demo: bool,
    pub(crate) light: bool,
    pub(crate) glass: bool,
    pub(crate) startup_smoke: bool,
    pub(crate) interaction_smoke: bool,
    pub(crate) a11y_fixture: bool,
    pub(crate) setup_requested: bool,
    pub(crate) fixture_run: bool,
}

impl LaunchArgs {
    pub(crate) fn from_env() -> Self {
        let args: Vec<String> = std::env::args().collect();
        let has = |flag: &str| args.iter().any(|arg| arg == flag);
        let a11y_fixture = has("--a11y-fixture");
        let interaction_smoke = cfg!(debug_assertions) && has("--interaction-smoke-test");
        let startup_smoke = !interaction_smoke && has("--smoke-test");
        let native_smoke = has("--smoke-test");
        let fixture_run = a11y_fixture || interaction_smoke || native_smoke;
        let demo = has("--demo") && !fixture_run;
        let explicit_data_dir = std::env::var_os(daily::DATA_DIR_ENV)
            .is_some_and(|value| !value.to_string_lossy().trim().is_empty());
        let data_dir = if demo {
            daily::demo_data_dir()
        } else if fixture_run && !explicit_data_dir {
            daily::smoke_data_dir()
        } else {
            daily::default_data_dir()
        };
        Self {
            data_dir,
            data_dir_overridden: explicit_data_dir,
            demo,
            light: has("--light"),
            glass: !has("--opaque"),
            startup_smoke,
            interaction_smoke,
            a11y_fixture,
            setup_requested: has("--setup"),
            fixture_run,
        }
    }
}

fn glass_fallback_active() -> bool {
    #[cfg(windows)]
    {
        ansa_platform_windows::window::host_backdrop_blur_unavailable()
    }
    #[cfg(not(windows))]
    {
        false
    }
}

impl Launcher {
    pub(crate) fn new(
        handle: AppHandle<Launcher>,
        args: LaunchArgs,
        main_window: Arc<Mutex<Option<WindowHandle>>>,
    ) -> Self {
        let commands = daily::builtin_commands();
        let engine = Engine::new(commands);
        let mut registry = ansa_alpha::build_registry();
        registry.register_provider(ansa_alpha::CatalogSearchProvider::new(
            engine.catalog().to_vec(),
        ));
        registry.register_provider(ansa_alpha::clipboard_provider(&[]));
        registry.register_provider(ansa_alpha::snippet_provider(
            &ansa_snippets::SnippetLibrary::new(),
        ));
        registry.register_provider(ansa_alpha::script_provider(
            &ansa_scripts::ScriptLibrary::new(),
        ));
        registry.register_provider(ansa_alpha::window_provider(&[]));

        let mut extensions = ansa_extensions::ExtensionHost::load(&args.data_dir);
        if let Some(label) = crate::extensions_remote::spotify_session_label(&args.data_dir) {
            extensions.set_spotify_session(Some(label));
        }
        let mut query = TextEdit::new("");
        query.focused = true;
        let feature_edit = TextEdit::new("");
        let action_edit = TextEdit::new("");
        let alias_edit = TextEdit::new("");
        let mut launcher = Self {
            handle,
            settings_window: None,
            settings_open: false,
            settings: SettingsState::default(),
            engine,
            registry,
            query,
            feature_edit,
            action_edit,
            alias_edit,
            home: Home::default(),
            home_selected: 0,
            local: LocalFeatures::default(),
            extensions,
            ai: crate::ai::AiState::default(),
            driver: None,
            data_dir: args.data_dir.clone(),
            storage_error: None,
            status: "Discovering applications…".to_owned(),
            detail: None,
            light: args.light,
            glass: args.glass,
            visible: true,
            demo: args.demo,
            demo_taskbar_window: false,
            demo_shadow_disabled: false,
            setup: None,
            panel: None,
            pending_deeplinks: VecDeque::new(),
            deeplink_confirm: None,
            deeplink_status_seq: 0,
            emoji_query: None,
            emoji_results: Vec::new(),
            emoji_selected: 0,
            emoji_error: None,
            hotkeys: Hotkeys::default(),
            native_entries: Vec::new(),
            icon_sources: BTreeMap::new(),
            catalog_skipped: Vec::new(),
            catalog_warning: None,
            persisted_settings: None,
            suppress_focus_dismiss: false,
            requested_height: 0.0,
            shrink_deadline: None,
            opaque_glass: false,
            last_power_check: Instant::now(),
            pending_initial_focus: true,
            startup_focus_attempts: 4,
            startup_smoke: args.startup_smoke,
            interaction_smoke: args.interaction_smoke,
            smoke_frames: 0,
            a11y_fixture: args.a11y_fixture,
            last_clipboard_poll: Instant::now(),
            last_script_poll: Instant::now(),
            settings_closed_at: None,
            main_window,
            confetti_overlays: Vec::new(),
            confetti_fires: 0,
            window: crate::window_editor::WindowConfig::default(),
            icon_pixels: Arc::new(Mutex::new(HashMap::new())),
            icon_pending: Arc::new(Mutex::new(HashSet::new())),
            spotify_login: None,
            next_spotify_login: 0,
            camera_dialog: None,
            next_camera_dialog_id: 0,
        };
        launcher.load(args);
        if cfg!(target_os = "macos") {
            launcher.sync_native_appearance();
        }
        launcher
    }

    fn load(&mut self, args: LaunchArgs) {
        let driver = if args.demo {
            match demo::open_profile(&self.data_dir) {
                Ok(driver) => Some(driver),
                Err(error) => {
                    eprintln!("Ansa demo profile: {error}");
                    ansa_alpha::DailyDriver::open(&self.data_dir).ok()
                }
            }
        } else if args.fixture_run {
            ansa_alpha::DailyDriver::open(&self.data_dir).ok()
        } else {
            match ansa_alpha::DailyDriver::open(&self.data_dir) {
                Ok(driver) => Some(driver),
                Err(error) => {
                    self.storage_error = Some(error.to_string());
                    None
                }
            }
        };
        self.driver = driver;
        self.ai_load();
        if let Some(driver) = self.driver.as_ref() {
            self.persisted_settings = Some(daily::read_persisted_settings(driver));
            if let Ok(Some(snapshot)) = driver.get_setting(SettingKey::LauncherPreferences)
                && let SettingValue::LauncherPreferences(prefs) = snapshot.value
            {
                self.home.preferences = prefs;
            }
            if let Ok(Some(snapshot)) = driver.get_setting(SettingKey::LauncherHistory)
                && let SettingValue::LauncherHistory(history) = snapshot.value
            {
                self.home.history = history;
            }
            if !self.light
                && let Some(daily::PersistedSettings { theme, .. }) =
                    self.persisted_settings.as_ref()
            {
                self.light = theme == "light";
            }
            self.local.clipboard_settings = crate::features::load_clipboard_settings(driver);
            if !self.demo
                && let Ok(Some(snapshot)) = driver.get_setting(SettingKey::Theme)
                && let SettingValue::Theme(theme) = snapshot.value
            {
                match theme {
                    StoredTheme::Light => self.light = true,
                    StoredTheme::Dark => self.light = false,
                    StoredTheme::System => {}
                }
            }
            self.setup = if args.setup_requested || !driver.onboarding().status().is_completed() {
                Some(SetupState::new(driver.onboarding()))
            } else {
                None
            };
        }
        let saved_hotkey = self
            .driver
            .as_ref()
            .map(crate::summon::saved)
            .unwrap_or(ansa_platform_api::hotkey::HotkeyBinding::DEFAULT)
            .canonical();
        if !args.fixture_run || self.a11y_fixture {
            let handle = self.handle.clone();
            self.hotkeys
                .install(Some(&saved_hotkey), move || handle.wake());
        }
        if let Some(setup) = self.setup.as_mut() {
            setup.sync_candidate(&self.hotkeys.label(ShortcutKind::Summon));
        }
        self.refresh_catalog_sync();
        self.ensure_local_services();
        {
            let handle = self.handle.clone();
            self.load_window_settings(move || handle.wake());
        }
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        self.load_unix_window_commands();
        self.refresh_ai_commands();
        if !self.demo && !self.fixture_run() {
            self.local.invocation = self.local.invocation.wrapping_add(1);
            self.local.insertion_target =
                ansa_platform_api::insertion::capture_insertion_target(None, self.local.invocation);
        }
        self.refresh_home();
        if self.demo {
            for (url, preview) in demo::link_previews() {
                let pixels = crate::features::LinkImagePixels {
                    image: preview
                        .image
                        .as_ref()
                        .and_then(crate::features::decode_preview_image),
                };
                self.local.link_pixels.insert(url.clone(), pixels);
                self.local.link_cache.insert(url, preview);
            }
            self.local.windows_fixture = Some(demo::window_fixtures());
        }
        if self.demo {
            // Demo mode never shows the first-run setup card.
            self.setup = None;
        }
        if args.a11y_fixture {
            self.status = format!(
                "{} built-in commands · accessibility fixture",
                self.engine.catalog().len()
            );
        }
        self.handle.set_color_scheme(if self.light {
            rune::ColorScheme::Light
        } else {
            rune::ColorScheme::Dark
        });
        self.shrink_deadline = None;
        self.opaque_glass = glass_fallback_active();
        self.sync_window_height_requested();
    }

    pub(crate) fn refresh_catalog_sync(&mut self) {
        let demo = self.demo;
        let discovery: Result<Vec<AppEntry>, String> = if demo {
            Ok(demo::app_entries())
        } else if self.a11y_fixture || self.demo || self.startup_smoke {
            Ok(Vec::new())
        } else {
            ansa_platform_api::discover_applications()
        };
        let result = daily::refresh_catalog(self.driver.as_mut(), discovery.clone());
        self.native_entries = discovery.unwrap_or_default();
        self.icon_sources = self
            .native_entries
            .iter()
            .filter_map(|entry| Some((CommandId::new(&entry.id).ok()?, entry.icon_source.clone()?)))
            .collect();
        match result {
            Ok(load) => {
                let summary = if demo {
                    format!("Demo mode · {}", load.summary())
                } else {
                    load.summary()
                };
                self.catalog_skipped = load.skipped;
                self.catalog_warning = load.warning.clone();
                self.replace_catalog(load.commands);
                self.status = match (&self.storage_error, &self.catalog_warning) {
                    (Some(error), warning) => {
                        let mut status = format!(
                            "{summary} · {}",
                            daily::storage_recovery(&self.data_dir, error)
                        );
                        if let Some(warning) = warning {
                            status.push_str(&format!(" · {warning}"));
                        }
                        status
                    }
                    (None, Some(warning)) => format!("{summary} · {warning}"),
                    (None, None) => summary,
                };
            }
            Err(error) => {
                self.status = match &self.storage_error {
                    Some(open_error) => daily::storage_recovery(&self.data_dir, open_error),
                    None => format!("Catalog refresh failed (previous catalog kept): {error}"),
                };
            }
        }
        self.rebuild_feature_providers();
        self.resync_search();
    }

    pub(crate) fn replace_catalog(&mut self, mut commands: Vec<Command>) {
        commands.retain(|command| {
            !matches!(command.kind, ansa_domain::CommandKind::Application { .. })
                || !self
                    .home
                    .history
                    .disabled_applications
                    .contains(command.id.as_str())
        });
        for command in &mut commands {
            if self
                .home
                .history
                .game_applications
                .contains(command.id.as_str())
            {
                command.keywords.push("game".to_owned());
                command.keywords.push("games".to_owned());
            }
        }
        self.engine.replace_catalog(commands);
        self.registry
            .register_provider(ansa_alpha::CatalogSearchProvider::new(
                self.engine.catalog().to_vec(),
            ));
        self.home_selected = self
            .home_selected
            .min(self.home_model_len().saturating_sub(1));
    }

    pub(crate) fn refresh_home(&mut self) {
        let running = self.local.active_run.as_ref().and_then(|(_, id)| {
            self.engine
                .catalog()
                .iter()
                .find(|command| {
                    command.id.namespace() == "launcher-run" && command.id.local() == id
                })
                .cloned()
        });
        let running_script = self.local.active_script_id.clone();
        let extension_commands = self.extensions.commands();
        self.home.model = home::assemble_home(
            self.engine
                .catalog()
                .iter()
                .cloned()
                .chain(extension_commands),
            &self.home.preferences,
            &self.home.history,
            running,
            home::current_hour(),
            running_script.as_deref(),
        );
        self.engine
            .replace_signals(home::search_signals(&self.home.history));
    }

    pub(crate) fn home_model_len(&self) -> usize {
        self.home.model.rows.len()
    }

    pub(crate) fn resync_search(&mut self) {
        self.refresh_home();
        let token = self.engine.query_token();
        self.refresh_provider_results(token);
    }

    pub(crate) fn theme(&self) -> Theme {
        Theme::new(self.light, self.glass)
    }

    pub(crate) fn icon_pixels_for(&self, source: &str) -> Option<Arc<rune::Pixels>> {
        if let Ok(cache) = self.icon_pixels.lock()
            && let Some(value) = cache.get(source)
        {
            return value.clone();
        }
        let should_load = self
            .icon_pending
            .lock()
            .map(|mut pending| pending.insert(source.to_owned()))
            .unwrap_or(false);
        if should_load {
            let source = source.to_owned();
            let data_dir = self.data_dir.clone();
            let cache = self.icon_pixels.clone();
            let pending = self.icon_pending.clone();
            let handle = self.handle.clone();
            std::thread::spawn(move || {
                let result = crate::features::load_native_icon(&source, &data_dir);
                if let Ok(mut pending) = pending.lock() {
                    pending.remove(&source);
                }
                if let Ok(mut cache) = cache.lock() {
                    cache.insert(source.clone(), result);
                }
                handle.update(|_launcher: &mut Launcher, _tx| {});
            });
        }
        None
    }

    pub(crate) fn shell_margin(&self) -> f32 {
        if self.demo && self.demo_shadow_disabled {
            0.0
        } else {
            theme::SHELL_MARGIN
        }
    }

    pub(crate) fn presentation(&self, query_resolved: bool) -> Presentation {
        Presentation::derive(
            !self.engine.query().trim().is_empty()
                || self.panel.is_some()
                || self.emoji_query.is_some()
                || query_resolved,
            self.local.mode.is_some()
                || self.local.form.is_some()
                || self.setup.is_some()
                || self.detail.is_some()
                || self.panel.is_some()
                || self.emoji_query.is_some(),
            self.panel.is_some()
                || self.home.alias_target.is_some()
                || self.deeplink_confirm.is_some(),
            self.home.preferences.window_mode,
        )
    }

    pub(crate) fn launcher_height(&self) -> f32 {
        if self.camera_active() {
            return theme::CAMERA_HEIGHT;
        }
        if self.local.form.is_some() {
            return theme::FORM_HEIGHT;
        }
        if self.setup.is_some() || self.local.mode.is_some() || self.detail.is_some() {
            return home::EXPANDED_HEIGHT;
        }
        self.presentation(false).height()
    }

    pub(crate) fn sync_window_height_requested(&mut self) {
        self.requested_height = 0.0;
    }

    fn apply_window_height(&mut self, tx: &mut Tx, height: f32) {
        if (height - self.requested_height).abs() > 0.5 {
            self.requested_height = height;
            tx.set_resize_anchor(rune::ResizeAnchor::TopLeft);
            tx.resize_window_instant((
                WIDTH + 2.0 * self.shell_margin(),
                height + 2.0 * theme::SHELL_MARGIN,
            ));
        }
    }

    /// Keeps the native window in step with the panel height while Rune animates
    /// the panel's layout frame. Growing makes room immediately so the panel can
    /// open downward; shrinking waits for the collapse animation to finish.
    pub(crate) fn sync_window_height(&mut self, tx: &mut Tx) {
        let target = self.launcher_height();
        if self.demo || self.fixture_run() {
            self.shrink_deadline = None;
            self.apply_window_height(tx, target);
            return;
        }
        if self.requested_height <= 0.5 {
            self.apply_window_height(tx, target);
            return;
        }
        if (target - self.requested_height).abs() <= 0.5 {
            self.shrink_deadline = None;
            return;
        }
        if target > self.requested_height {
            self.shrink_deadline = None;
            self.apply_window_height(tx, target);
            tx.animated();
        } else if self.shrink_deadline.is_none() {
            self.shrink_deadline = Some(Instant::now() + Duration::from_millis(380));
            tx.animated();
        }
    }

    /// Applies the current launcher size to the main window without touching
    /// the Settings window. The top-left anchor keeps the compact search bar at
    /// the same screen position as the expanded header.
    fn sync_main_window_size(&mut self) {
        let wanted = self.launcher_height();
        self.shrink_deadline = None;
        self.requested_height = wanted;
        let size = (
            WIDTH + 2.0 * self.shell_margin(),
            wanted + 2.0 * theme::SHELL_MARGIN,
        );
        if let Ok(slot) = self.main_window.lock()
            && let Some(window) = slot.as_ref()
        {
            window.set_resize_anchor(rune::ResizeAnchor::TopLeft);
            window.resize_instant(size);
        }
    }

    pub(crate) fn activate_native_window(&self) -> bool {
        #[cfg(windows)]
        if let Some(hwnd) = self.native_hwnd() {
            return matches!(
                ansa_platform_windows::window::focus_own_window(hwnd as u64),
                Ok(ansa_platform_windows::window::NativeWindowOutcome::Applied)
            );
        }
        #[cfg(target_os = "linux")]
        if ansa_platform_api::host_lifecycle::HostBackend::current()
            == ansa_platform_api::host_lifecycle::HostBackend::X11
        {
            // A retained launcher keeps the workspace it was last mapped on.
            // Move it to the current workspace before Rune maps and focuses it.
            let _ = ansa_platform_api::host_lifecycle::HostLifecycle::current()
                .x11_launcher_follow_workspace("dev.ansa.launcher");
        }
        true
    }

    fn sync_native_appearance(&self) {
        self.handle.set_color_scheme(if self.light {
            rune::ColorScheme::Light
        } else {
            rune::ColorScheme::Dark
        });
    }

    pub(crate) fn toggle_application_enabled(&mut self, id: &CommandId) {
        let mut history = self.home.history.clone();
        let enabled = history.disabled_applications.remove(id.as_str());
        if !enabled {
            history.disabled_applications.insert(id.as_str().to_owned());
        }
        self.save_application_history(
            history,
            if enabled {
                "Command enabled"
            } else {
                "Command disabled"
            },
        );
    }

    pub(crate) fn toggle_application_game(&mut self, id: &CommandId) {
        let mut history = self.home.history.clone();
        let was_game = history.game_applications.remove(id.as_str());
        if !was_game {
            history.game_applications.insert(id.as_str().to_owned());
        }
        self.save_application_history(
            history,
            if was_game {
                "Application no longer treated as a game"
            } else {
                "Application added to game search"
            },
        );
    }

    fn save_application_history(&mut self, history: ansa_storage::LauncherHistory, notice: &str) {
        let Some(driver) = self.driver.as_ref() else {
            self.status = "Profile storage is unavailable".to_owned();
            return;
        };
        let result = driver
            .get_setting(SettingKey::LauncherHistory)
            .and_then(|setting| {
                driver.set_setting(
                    SettingKey::LauncherHistory,
                    &SettingValue::LauncherHistory(history.clone()),
                    setting.and_then(|setting| setting.revision),
                )
            });
        match result {
            Ok(_) => {
                self.home.history = history;
                self.refresh_catalog_sync();
                self.status = notice.to_owned();
            }
            Err(error) => self.status = format!("Could not save application settings: {error}"),
        }
    }

    pub(crate) fn toggle_theme(&mut self) {
        self.light = !self.light;
        self.sync_native_appearance();
        if let Some(driver) = self.driver.as_ref() {
            let revision = driver
                .get_setting(SettingKey::Theme)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision);
            let theme = if self.light {
                StoredTheme::Light
            } else {
                StoredTheme::Dark
            };
            let _ = driver.set_setting(SettingKey::Theme, &SettingValue::Theme(theme), revision);
        }
    }

    pub(crate) fn toggle_glass(&mut self) {
        self.glass = !self.glass;
    }

    pub(crate) fn show_settings(&mut self, tx: &mut Tx) {
        if self.settings_open {
            if let Some(window) = &self.settings_window {
                window.focus();
            }
            return;
        }
        self.leave_camera_on_hide();
        self.settings_open = true;
        self.suppress_focus_dismiss = true;
        self.ai_prepare_fields();
        self.ai_refresh_cli();
        self.settings.reset_open();
        self.refresh_deeplink_registration_status();
        self.deeplink_confirm = None;
        self.handle.hide();
        self.visible = false;
        if self.settings_window.is_none() {
            self.settings_window = Some(self.handle.open_shared_window(settings_spec()));
        }
        if let Some(window) = &self.settings_window {
            window.open();
            window.focus();
        }
        tx.instant();
    }

    pub(crate) fn close_settings_window(&mut self) {
        if let Some(window) = &self.settings_window {
            window.close();
        }
    }

    /// Opens the native Settings window on the Extensions tab with the given
    /// real catalog command selected (Actions -> Configure Command). Closing
    /// Settings restores the launcher query with its text selected.
    pub(crate) fn open_settings_for_command(&mut self, command_id: &str, tx: &mut Tx) {
        self.settings.section = crate::settings::EXTENSIONS_SECTION_INDEX;
        self.settings.selected_command = Some(command_id.to_owned());
        self.settings.restore_search_selection = true;
        self.show_settings(tx);
    }

    pub(crate) fn open_setup_from_settings(&mut self, reset: bool, tx: &mut Tx) {
        let Some(driver) = self.driver.as_ref() else {
            return;
        };
        let mut onboarding = driver.onboarding();
        if reset {
            let _ = onboarding.reset();
        } else if onboarding.status().is_completed() {
            let _ = onboarding.restart_from_settings(ansa_onboarding::Step::Welcome);
        }
        let mut state = SetupState::new(onboarding);
        state.sync_candidate(&self.hotkeys.label(ShortcutKind::Summon));
        self.setup = Some(state);
        self.settings_open = false;
        self.suppress_focus_dismiss = false;
        self.visible = true;
        self.settings_closed_at = Some(Instant::now());
        self.sync_main_window_size();
        self.close_settings_window();
        self.handle.open();
        self.handle.focus();
        self.activate_native_window();
        self.query = TextEdit::new("");
        self.feature_edit = TextEdit::new("");
        self.query.focused = true;
        self.engine.set_query("");
        tx.focus("search", false);
        self.sync_window_height(tx);
    }

    pub(crate) fn on_settings_closed(&mut self) {
        if !self.settings_open {
            return;
        }
        self.settings_open = false;
        self.suppress_focus_dismiss = false;
        self.visible = true;
        self.settings_closed_at = Some(Instant::now());
        self.sync_main_window_size();
        self.handle.open();
        self.handle.focus();
        self.activate_native_window();
    }

    pub(crate) fn dismiss(&mut self, restore: bool) {
        if !self.visible {
            return;
        }
        self.close_quick_look();
        self.leave_camera_on_hide();
        self.deeplink_confirm = None;
        self.pending_deeplinks.clear();
        self.visible = false;
        self.handle.hide();
        if restore && self.home.preferences.reset == ansa_storage::RootReset::Immediate {
            self.query = TextEdit::new("");
            self.feature_edit = TextEdit::new("");
            self.engine.set_query("");
            self.query.focused = true;
            self.leave_feature_mode();
            self.panel = None;
            self.emoji_query = None;
            self.detail = None;
            self.sync_window_height_requested();
        }
    }

    pub(crate) fn summon(&mut self, tx: &mut Tx) {
        let was_hidden = !self.visible;
        if was_hidden {
            self.capture_insertion_target();
        }
        #[cfg(windows)]
        if !self.demo && !self.fixture_run() {
            self.local.window_target = ansa_platform_api::window::management::capture_foreground();
        }
        #[cfg(target_os = "linux")]
        if !self.demo && !self.fixture_run() {
            self.local.x11_placement_target =
                ansa_platform_api::window::management::capture_x11_placement_target()
                    .ok()
                    .flatten();
            let commands =
                ansa_platform_api::window::management::x11_command_ids().unwrap_or_default();
            if commands != self.local.unix_window_commands {
                self.local.unix_window_commands = commands;
                self.rebuild_feature_providers();
                self.resync_search();
            }
        }
        self.visible = true;
        self.handle.open();
        self.handle.focus();
        self.activate_native_window();
        self.last_clipboard_poll = Instant::now();
        if self.local.mode.is_none() && self.setup.is_none() {
            let key = if self.local.form.is_some() {
                "form-0"
            } else {
                self.query.focused = true;
                "search"
            };
            tx.focus_when_shown(key, false);
        }
        if self.home.preferences.reset == ansa_storage::RootReset::Immediate {
            self.query = TextEdit::new("");
            self.engine.set_query("");
            self.query.focused = true;
        }
        self.sync_window_height_requested();
    }

    pub(crate) fn capture_insertion_target(&mut self) {
        if self.demo || self.fixture_run() {
            return;
        }
        self.local.invocation = self.local.invocation.wrapping_add(1);
        self.local.insertion_target = ansa_platform_api::insertion::capture_insertion_target(
            self.native_hwnd(),
            self.local.invocation,
        );
    }

    pub(crate) fn summon_or_dismiss(&mut self, tx: &mut Tx) {
        let foreground = self.visible
            && self
                .settings_closed_at
                .is_none_or(|at| at.elapsed() > Duration::from_millis(200));
        if foreground {
            self.dismiss(true);
        } else {
            self.summon(tx);
        }
    }

    pub(crate) fn apply_preference(&mut self, control: PreferenceControl) {
        let prefs = &mut self.home.preferences;
        match control {
            PreferenceControl::Compact => prefs.window_mode = WindowMode::Compact,
            PreferenceControl::Expanded => prefs.window_mode = WindowMode::Expanded,
            PreferenceControl::Strip => prefs.compact_favorites = !prefs.compact_favorites,
            PreferenceControl::Navigation => {
                prefs.expand_on_navigation = !prefs.expand_on_navigation
            }
            PreferenceControl::Favorites => prefs.show_favorites = !prefs.show_favorites,
            PreferenceControl::Suggestions => prefs.show_suggestions = !prefs.show_suggestions,
            PreferenceControl::Commands => prefs.show_commands = !prefs.show_commands,
            PreferenceControl::Runs => prefs.show_active_runs = !prefs.show_active_runs,
            PreferenceControl::Usage => prefs.learn_usage = !prefs.learn_usage,
            PreferenceControl::WindowsKey => prefs.bare_win = !prefs.bare_win,
            PreferenceControl::Reset => {
                prefs.reset = match prefs.reset {
                    ansa_storage::RootReset::Immediate => ansa_storage::RootReset::After15Seconds,
                    ansa_storage::RootReset::After15Seconds => {
                        ansa_storage::RootReset::After30Seconds
                    }
                    ansa_storage::RootReset::After30Seconds => {
                        ansa_storage::RootReset::After60Seconds
                    }
                    ansa_storage::RootReset::After60Seconds => ansa_storage::RootReset::Remember,
                    ansa_storage::RootReset::Remember => ansa_storage::RootReset::Immediate,
                };
            }
            PreferenceControl::ClearUsage => {
                self.home.history.usage.clear();
            }
            PreferenceControl::RemoveMissing => {
                let available: std::collections::HashSet<String> = self
                    .engine
                    .catalog()
                    .iter()
                    .map(|command| command.id.as_str().to_owned())
                    .collect();
                self.home
                    .history
                    .favorites
                    .retain(|id| available.contains(id));
            }
        }
        self.save_launcher_preferences();
        let history = self.home.history.clone();
        if let Some(driver) = self.driver.as_ref() {
            let history_revision = driver
                .get_setting(SettingKey::LauncherHistory)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision);
            let _ = driver.set_setting(
                SettingKey::LauncherHistory,
                &SettingValue::LauncherHistory(history),
                history_revision,
            );
        }
        self.refresh_home();
    }

    /// Persists the current launcher preferences through the revisioned settings API.
    pub(crate) fn save_launcher_preferences(&self) {
        let Some(driver) = self.driver.as_ref() else {
            return;
        };
        let revision = driver
            .get_setting(SettingKey::LauncherPreferences)
            .ok()
            .flatten()
            .and_then(|snapshot| snapshot.revision);
        let _ = driver.set_setting(
            SettingKey::LauncherPreferences,
            &SettingValue::LauncherPreferences(self.home.preferences.clone()),
            revision,
        );
    }

    pub(crate) fn toggle_favorite(&mut self, id: &CommandId) {
        let on = !self
            .home
            .history
            .favorites
            .iter()
            .any(|favorite| favorite == id.as_str());
        if on {
            self.home.history.favorites.push(id.as_str().to_owned());
        } else {
            self.home
                .history
                .favorites
                .retain(|favorite| favorite != id.as_str());
        }
        if let Some(driver) = self.driver.as_ref() {
            let revision = driver
                .get_setting(SettingKey::LauncherHistory)
                .ok()
                .flatten()
                .and_then(|snapshot| snapshot.revision);
            let _ = driver.set_setting(
                SettingKey::LauncherHistory,
                &SettingValue::LauncherHistory(self.home.history.clone()),
                revision,
            );
        }
        self.refresh_home();
        self.status = if on {
            format!("Added {} to favorites", id.as_str())
        } else {
            format!("Removed {} from favorites", id.as_str())
        };
    }

    pub(crate) fn record_use(&mut self, id: &CommandId) {
        if self.home.preferences.learn_usage {
            let hour = home::current_hour();
            let entry = self
                .home
                .history
                .usage
                .entry(id.as_str().to_owned())
                .or_insert(ansa_storage::LauncherUse {
                    count: 0,
                    last_used_hour: hour,
                });
            entry.count = entry.count.saturating_add(1);
            entry.last_used_hour = hour;
            if self.home.history.usage.len() > 512
                && let Some(oldest) = self
                    .home
                    .history
                    .usage
                    .iter()
                    .min_by_key(|(_, usage)| usage.last_used_hour)
                    .map(|(id, _)| id.clone())
            {
                self.home.history.usage.remove(&oldest);
            }
            if let Some(driver) = self.driver.as_ref() {
                let revision = driver
                    .get_setting(SettingKey::LauncherHistory)
                    .ok()
                    .flatten()
                    .and_then(|snapshot| snapshot.revision);
                let _ = driver.set_setting(
                    SettingKey::LauncherHistory,
                    &SettingValue::LauncherHistory(self.home.history.clone()),
                    revision,
                );
            }
        }
        self.engine.record_use(id);
    }

    pub(crate) fn settings_summary(&self) -> crate::settings::SettingsSummary {
        crate::settings::SettingsSummary {
            applications: format!("{} applications", self.native_entries.len()),
            summon: self.hotkeys.label(ShortcutKind::Summon),
            appearance: format!(
                "{} · {}",
                if self.light { "Light" } else { "Dark" },
                if self.glass { "Glass" } else { "Solid" }
            ),
            vault: self
                .driver
                .as_ref()
                .and_then(|driver| driver.vault_status())
                .map_or_else(
                    || "Unavailable".to_owned(),
                    |status| {
                        let mode = match status.mode {
                            ansa_vault::VaultMode::WindowsDpapi => "DPAPI",
                            ansa_vault::VaultMode::MacosKeychain => "Keychain",
                            ansa_vault::VaultMode::LinuxSecretService => "Secret Service",
                            ansa_vault::VaultMode::Passphrase => "Passphrase",
                            ansa_vault::VaultMode::MemoryOnly => "Memory only",
                            _ => "Vault",
                        };
                        let state = if status.state == ansa_vault::VaultState::Ready {
                            "Ready"
                        } else {
                            "Locked"
                        };
                        format!("{mode} · {state}")
                    },
                ),
            storage: format!("{}", self.data_dir.display()),
        }
    }
}

/// The Rune single-instance claim id for a real launch. A profile selected via
/// `ANSA_DATA_DIR` gets its own channel so separate profiles can run side by
/// side; the default launch keeps the stable application id.
pub(crate) fn instance_id_for(args: &LaunchArgs) -> String {
    if !args.data_dir_overridden || args.demo || args.fixture_run {
        return BASE_INSTANCE_ID.to_owned();
    }
    let default_dir = daily::resolve_data_dir(|key| {
        if key == daily::DATA_DIR_ENV {
            None
        } else {
            std::env::var_os(key)
        }
    });
    profile_instance_id(&args.data_dir, &default_dir)
}

fn stable_profile_path(path: &Path, create: bool) -> PathBuf {
    if create {
        let _ = std::fs::create_dir_all(path);
    }
    std::fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(path))
                .unwrap_or_else(|_| path.to_path_buf())
        }
    })
}

fn profile_instance_id(data_dir: &Path, default_dir: &Path) -> String {
    let stable = stable_profile_path(data_dir, true);
    let default_stable = stable_profile_path(default_dir, false);
    if stable == default_stable {
        return BASE_INSTANCE_ID.to_owned();
    }
    let digest = Sha256::digest(stable.to_string_lossy().as_bytes());
    let mut suffix = String::with_capacity(16);
    for byte in digest.iter().take(8) {
        use std::fmt::Write as _;
        let _ = write!(&mut suffix, "{byte:02x}");
    }
    format!("{BASE_INSTANCE_ID}.{suffix}")
}

fn block_on<F: Future>(future: F) -> F::Output {
    struct ThreadWaker(std::thread::Thread);
    impl Wake for ThreadWaker {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Waker::from(Arc::new(ThreadWaker(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}

impl Launcher {
    fn resolve_any_root_command(&self, id: &CommandId) -> Option<Command> {
        if let Some(command) = self
            .engine
            .catalog()
            .iter()
            .find(|command| &command.id == id)
            .cloned()
        {
            return Some(command);
        }
        self.extensions
            .commands()
            .into_iter()
            .find(|command| &command.id == id)
    }

    pub(crate) fn resolve_linkable_root_command(&self, id: &CommandId) -> Option<Command> {
        let command = self.resolve_any_root_command(id).or_else(|| {
            if id.namespace() != "builtin" {
                return None;
            }
            self.engine
                .catalog()
                .iter()
                .find(|command| ansa_alpha::deeplink::target_id(command).as_ref() == Some(id))
                .cloned()
        })?;
        ansa_alpha::deeplink::command_url(&command)?;
        Some(command)
    }

    /// Queues one URL delivered by Rune's `on_open_url` hook. Parsing and
    /// catalog eligibility are checked later so blocked surfaces can defer it.
    pub(crate) fn queue_deeplink_url(&mut self, url: &str) {
        let request = match ansa_alpha::deeplink::parse(url) {
            Ok(id) => DeeplinkRequest::Command(id),
            Err(error) => DeeplinkRequest::Invalid(format!(
                "This link isn't a valid ansa: command link ({error})."
            )),
        };
        if self.pending_deeplinks.len() >= MAX_PENDING_DEEPLINKS {
            self.pending_deeplinks.pop_front();
        }
        self.pending_deeplinks.push_back(request);
    }

    fn deeplink_blocked(&self) -> bool {
        self.settings_open
            || self.setup.is_some()
            || self.local.form.is_some()
            || self.window.editor.is_some()
            || self.ai.quick.open
            || self.local.clipboard_edit.is_some()
            || self.local.quick_look.is_some()
            || self.local.active_run.is_some()
            || self.extension_running()
            || self.extension_remote_busy()
            || self.local.mode.is_some()
            || self.home.alias_target.is_some()
            || self.ai.quick.stream.streaming
            || self.ai.chat.stream.streaming
            || self
                .ai
                .qa_panel
                .as_ref()
                .is_some_and(|panel| panel.panel.streaming)
    }

    /// Shows the next queued link once no confirmation is pending and the
    /// launcher isn't on onboarding, Settings or a busy child surface.
    pub(crate) fn process_pending_deeplinks(&mut self, tx: &mut Tx) -> bool {
        if self.deeplink_confirm.is_some() || self.deeplink_blocked() {
            return false;
        }
        let Some(request) = self.pending_deeplinks.pop_front() else {
            return false;
        };
        self.present_deeplink(request, tx);
        true
    }

    fn present_deeplink(&mut self, request: DeeplinkRequest, tx: &mut Tx) {
        self.panel = None;
        self.detail = None;
        self.emoji_query = None;
        self.emoji_results.clear();
        self.emoji_error = None;
        self.action_edit = TextEdit::new("");
        let confirm = match request {
            DeeplinkRequest::Command(id) => {
                if let Some(command) = self.resolve_linkable_root_command(&id) {
                    let url = ansa_alpha::deeplink::command_url(&command).unwrap_or_default();
                    DeeplinkConfirm {
                        command_id: Some(id),
                        title: command.title.clone(),
                        detail: "A link is asking ansa to run this command. Nothing runs until you choose Run.".to_owned(),
                        url: Some(url),
                        runnable: true,
                        focus: DeeplinkConfirmFocus::Cancel,
                    }
                } else {
                    let known = self.resolve_any_root_command(&id);
                    let title = known
                        .as_ref()
                        .map(|command| command.title.clone())
                        .unwrap_or_else(|| "Command unavailable".to_owned());
                    let detail = match known {
                        Some(command) if !ansa_alpha::deeplink::is_linkable(&command) => {
                            format!(
                                "“{}” can't be opened from an external command link.",
                                command.title
                            )
                        }
                        Some(_) => "This command isn't available in the current profile right now."
                            .to_owned(),
                        None => {
                            "This link points to a command that isn't in this profile's catalog."
                                .to_owned()
                        }
                    };
                    DeeplinkConfirm {
                        command_id: Some(id),
                        title,
                        detail,
                        url: None,
                        runnable: false,
                        focus: DeeplinkConfirmFocus::Cancel,
                    }
                }
            }
            DeeplinkRequest::Invalid(message) => DeeplinkConfirm {
                command_id: None,
                title: "Invalid command link".to_owned(),
                detail: message,
                url: None,
                runnable: false,
                focus: DeeplinkConfirmFocus::Cancel,
            },
        };
        self.deeplink_confirm = Some(confirm);
        self.show_launcher_for_deeplink(tx);
    }

    fn show_launcher_for_deeplink(&mut self, tx: &mut Tx) {
        if !self.visible {
            self.summon(tx);
        } else {
            self.handle.open();
            self.handle.focus();
            self.activate_native_window();
        }
        self.visible = true;
        if self.local.mode.is_none() && self.local.form.is_none() {
            self.query.focused = true;
            tx.focus("search", false);
        }
        self.sync_window_height(tx);
    }

    fn show_blocked_deeplink(&mut self, command_id: Option<CommandId>, detail: &str) {
        self.deeplink_confirm = Some(DeeplinkConfirm {
            command_id,
            title: "Command link blocked".to_owned(),
            detail: detail.to_owned(),
            url: None,
            runnable: false,
            focus: DeeplinkConfirmFocus::Cancel,
        });
    }

    pub(crate) fn set_deeplink_confirm_focus(&mut self, focus: DeeplinkConfirmFocus) {
        let Some(confirm) = self.deeplink_confirm.as_mut() else {
            return;
        };
        if focus == DeeplinkConfirmFocus::Run && !confirm.runnable {
            return;
        }
        confirm.focus = focus;
    }

    pub(crate) fn toggle_deeplink_confirm_focus(&mut self) {
        let Some(confirm) = self.deeplink_confirm.as_mut() else {
            return;
        };
        if !confirm.runnable {
            confirm.focus = DeeplinkConfirmFocus::Cancel;
            return;
        }
        confirm.focus = match confirm.focus {
            DeeplinkConfirmFocus::Run => DeeplinkConfirmFocus::Cancel,
            DeeplinkConfirmFocus::Cancel => DeeplinkConfirmFocus::Run,
        };
    }

    pub(crate) fn activate_deeplink_confirm(&mut self, tx: &mut Tx) {
        let run = self
            .deeplink_confirm
            .as_ref()
            .is_some_and(|confirm| confirm.runnable && confirm.focus == DeeplinkConfirmFocus::Run);
        if run {
            self.run_deeplink_confirm(tx);
        } else {
            self.cancel_deeplink_confirm(tx);
        }
    }

    pub(crate) fn cancel_deeplink_confirm(&mut self, tx: &mut Tx) {
        if self.deeplink_confirm.take().is_none() {
            return;
        }
        if self.setup.is_none()
            && self.local.mode.is_none()
            && self.local.form.is_none()
            && !self.settings_open
        {
            self.query.focused = true;
            tx.focus("search", false);
        }
        self.sync_window_height(tx);
    }

    pub(crate) fn run_deeplink_confirm(&mut self, tx: &mut Tx) {
        let Some(confirm) = self.deeplink_confirm.take() else {
            return;
        };
        if !confirm.runnable {
            return;
        }
        let Some(id) = confirm.command_id else {
            return;
        };
        if self.deeplink_blocked() {
            self.show_blocked_deeplink(
                Some(id),
                "Finish setup, close Settings, or wait for the current task before opening this link.",
            );
            self.sync_window_height(tx);
            return;
        }
        let Some(command) = self.resolve_linkable_root_command(&id) else {
            let title = self
                .resolve_any_root_command(&id)
                .map(|command| command.title)
                .unwrap_or_else(|| "Command unavailable".to_owned());
            self.deeplink_confirm = Some(DeeplinkConfirm {
                command_id: Some(id),
                title,
                detail:
                    "This command is no longer available in this profile, so the link wasn't run."
                        .to_owned(),
                url: None,
                runnable: false,
                focus: DeeplinkConfirmFocus::Cancel,
            });
            self.sync_window_height(tx);
            return;
        };
        self.panel = None;
        self.detail = None;
        self.emoji_query = None;
        self.emoji_results.clear();
        self.action_edit = TextEdit::new("");
        self.execute_root_command(&command, tx);
        self.sync_window_height(tx);
    }

    /// Brings back the running launcher when a normal app launch is forwarded
    /// through `single_instance`. Settings keeps its own foreground behavior.
    pub(crate) fn on_reopen(&mut self, tx: &mut Tx) -> bool {
        if self.settings_open {
            if let Some(window) = &self.settings_window {
                window.open();
                window.focus();
            }
            return true;
        }
        if !self.visible {
            self.summon(tx);
        } else {
            self.handle.open();
            self.handle.focus();
            self.activate_native_window();
        }
        self.visible = true;
        self.sync_window_height(tx);
        true
    }

    pub(crate) fn on_open_url(&mut self, url: &str, tx: &mut Tx) {
        self.queue_deeplink_url(url);
        self.process_pending_deeplinks(tx);
    }

    pub(crate) fn refresh_deeplink_registration_status(&mut self) {
        self.deeplink_status_seq = self.deeplink_status_seq.wrapping_add(1);
        let seq = self.deeplink_status_seq;
        self.settings.deeplink.checking = true;
        self.settings.deeplink.error = None;
        let handle = self.handle.clone();
        let query_handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = block_on(query_handle.url_scheme_status(ansa_alpha::deeplink::SCHEME));
            handle.update(move |s, _tx| {
                if s.deeplink_status_seq != seq {
                    return;
                }
                let state = &mut s.settings.deeplink;
                state.checking = false;
                match result {
                    Ok(status) => {
                        state.error = None;
                        if status
                            .handler
                            .as_ref()
                            .is_some_and(|handler| handler.is_current_app)
                        {
                            state.state = DeeplinkHandlerState::Registered;
                        } else if let Some(handler) = status.handler {
                            let name = handler
                                .name
                                .or(handler.id)
                                .unwrap_or_else(|| "Another application".to_owned());
                            state.state = DeeplinkHandlerState::Other(name);
                        } else if status.can_claim {
                            state.state = DeeplinkHandlerState::NotRegistered;
                        } else {
                            state.state = DeeplinkHandlerState::Unsupported;
                        }
                    }
                    Err(error) => {
                        state.state = DeeplinkHandlerState::Error(error.to_string());
                        state.error = Some(format!("Could not check ansa: link handler: {error}"));
                    }
                }
            });
        });
    }

    pub(crate) fn register_deeplink_scheme(&mut self, tx: &mut Tx) {
        if self.demo {
            self.settings.deeplink.error =
                Some("Command link registration is disabled in demo mode.".to_owned());
            return;
        }
        if self.fixture_run() {
            self.settings.deeplink.error =
                Some("Command link registration is disabled in test runs.".to_owned());
            return;
        }
        if self.settings.deeplink.busy {
            return;
        }
        self.deeplink_status_seq = self.deeplink_status_seq.wrapping_add(1);
        let seq = self.deeplink_status_seq;
        self.settings.deeplink.busy = true;
        self.settings.deeplink.checking = false;
        self.settings.deeplink.notice = None;
        self.settings.deeplink.error = None;
        let handle = self.handle.clone();
        let request_handle = self.handle.clone();
        std::thread::spawn(move || {
            let result = block_on(request_handle.register_url_scheme(ansa_alpha::deeplink::SCHEME));
            handle.update(move |s, _tx| {
                if s.deeplink_status_seq != seq {
                    return;
                }
                let ok = result.is_ok();
                {
                    let state = &mut s.settings.deeplink;
                    state.busy = false;
                    match result {
                        Ok(()) => {
                            state.notice = Some(
                                "Registered ansa: links to open in ansa for this user.".to_owned(),
                            );
                            state.error = None;
                        }
                        Err(error) => {
                            state.notice = None;
                            state.error = Some(format!("Could not register ansa: links: {error}"));
                        }
                    }
                }
                if ok {
                    s.refresh_deeplink_registration_status();
                }
            });
        });
        let _ = tx;
    }

    pub(crate) fn poll(&mut self, _now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;
        let (ai_changed, ai_active) = crate::ai::poll_ai(self, tx);
        changed |= ai_changed;
        if self.process_pending_deeplinks(tx) {
            changed = true;
        }
        if self.poll_camera() {
            changed = true;
        }
        if self.last_power_check.elapsed() >= Duration::from_secs(1) {
            self.last_power_check = Instant::now();
            let fallback = glass_fallback_active();
            if fallback != self.opaque_glass {
                self.opaque_glass = fallback;
                changed = true;
            }
        }
        // Global shortcuts.
        let queued = self.hotkeys.queue.drain();
        for (kind, at, event) in queued {
            if at.elapsed() > Duration::from_secs(2) {
                continue;
            }
            if !self.hotkeys.accepts(kind, event) {
                continue;
            }
            if self.record_registered_hotkey(kind) {
                changed = true;
                continue;
            }
            match kind {
                ShortcutKind::Summon => {
                    if self.setup_shortcut_recording() {
                        if self.setup_capture_active_shortcut() {
                            changed = true;
                        }
                    } else {
                        self.summon_or_dismiss(tx);
                        changed = true;
                    }
                }
                ShortcutKind::ClipboardHistory => {
                    self.open_clipboard_shortcut(tx);
                    changed = true;
                }
                ShortcutKind::ClipboardSequential => {
                    self.sequential_clipboard_paste(tx);
                    changed = true;
                }
            }
        }
        if cfg!(windows) && self.setup_shortcut_recording() && self.poll_setup_recorder() {
            changed = true;
        }
        if self.poll_window_hotkeys() {
            changed = true;
        }
        // Clipboard capture on a low-frequency cadence.
        if !self.demo
            && !self.fixture_run()
            && self.local.clipboard_settings.enabled
            && self.last_clipboard_poll.elapsed() >= Duration::from_millis(700)
        {
            self.last_clipboard_poll = Instant::now();
            if self.poll_clipboard_capture() {
                changed = true;
            }
        }
        if !self.demo && !self.fixture_run() && self.poll_ocr() {
            changed = true;
        }
        if self.poll_scripts() {
            changed = true;
        }
        if self.poll_extension_run() {
            changed = true;
        }
        if self.poll_extension_remote() {
            changed = true;
        }
        if self.local.active_run.is_some()
            && self.last_script_poll.elapsed() >= Duration::from_millis(40)
        {
            self.last_script_poll = Instant::now();
        }
        if self.startup_focus_attempts > 0 && self.native_hwnd().is_some() {
            self.startup_focus_attempts -= 1;
            if self.activate_native_window() {
                self.startup_focus_attempts = 0;
            }
        }
        if self.pending_initial_focus {
            self.pending_initial_focus = false;
            if self.setup.is_none()
                && self.local.mode.is_none()
                && self.local.form.is_none()
                && !self.settings_open
            {
                self.query.focused = true;
                tx.focus_when_shown("search", false);
            }
        }
        if self.requested_height <= 0.5 {
            let target = self.launcher_height();
            self.apply_window_height(tx, target);
        }
        if let Some(deadline) = self.shrink_deadline
            && Instant::now() >= deadline
        {
            self.shrink_deadline = None;
            let target = self.launcher_height();
            if target < self.requested_height - 0.5 {
                self.apply_window_height(tx, target);
                changed = true;
            }
        }
        let shrink_pending = self.shrink_deadline.is_some();
        if self.startup_smoke {
            self.smoke_frames += 1;
            if self.smoke_frames >= 2 {
                self.startup_smoke = false;
                smoke::startup_marker();
                tx.quit();
            }
        }
        if self.interaction_smoke && self.smoke_frames == 0 {
            self.smoke_frames = 1;
            smoke::run(self, tx);
        }
        // Keep a lightweight poll timer for clipboard capture, OCR and shortcut queues.
        let camera_fast = self.camera_needs_fast_tick();
        let wake = if (cfg!(windows) && self.setup_shortcut_recording()) || camera_fast {
            Duration::from_millis(16)
        } else if (self.startup_smoke && self.smoke_frames < 2) || shrink_pending {
            Duration::from_millis(30)
        } else if self.camera_active()
            || self.quick_look_has_media()
            || ai_active
            || self.ai.quick.stream.streaming
            || self.ai.chat.stream.streaming
            || self
                .ai
                .qa_panel
                .as_ref()
                .is_some_and(|panel| panel.panel.streaming)
        {
            Duration::from_millis(33)
        } else if self.local.active_run.is_some()
            || self.extension_running()
            || self.extension_remote_busy()
        {
            Duration::from_millis(80)
        } else if !self.demo
            && !self.fixture_run()
            && (self.local.clipboard_settings.enabled || self.ocr_work_pending())
        {
            Duration::from_millis(250)
        } else {
            Duration::from_millis(1000)
        };
        tx.wake_after(wake);
        changed
    }

    pub(crate) fn fixture_run(&self) -> bool {
        self.startup_smoke || self.interaction_smoke || self.a11y_fixture
    }

    pub(crate) fn native_hwnd(&self) -> Option<isize> {
        #[cfg(windows)]
        {
            let slot = self.main_window.lock().ok()?;
            let window = slot.as_ref()?;
            window
                .with_raw_handle(|handle| match handle.as_raw() {
                    rune::raw_window_handle::RawWindowHandle::Win32(win32) => {
                        Some(win32.hwnd.get())
                    }
                    _ => None,
                })
                .ok()
                .flatten()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
}

pub(crate) fn main_window_options(glass: bool, demo: bool) -> WindowOptions {
    let _ = demo;
    let options = WindowOptions::launcher_panel()
        .visible(true)
        .transparent(true)
        .always_on_top(true)
        .resizable(false)
        .min_size((0.0, 0.0))
        .macos(|mac| mac.shadow(false));
    #[cfg(windows)]
    let options = options.windows(|windows| windows.tool_window(true).no_activate(false));
    #[cfg(target_os = "linux")]
    let options = options.linux(|linux| linux.skip_taskbar(true));
    let _ = glass;
    options
}

pub(crate) fn main_spec() -> rune::AppSpec<Launcher> {
    rune::AppSpec {
        fonts: &[
            include_bytes!("../assets/fonts/Geist-Regular.ttf"),
            include_bytes!("../assets/fonts/Geist-Medium.ttf"),
            include_bytes!("../assets/fonts/Geist-SemiBold.ttf"),
            include_bytes!("../assets/fonts/GeistMono-Regular.ttf"),
            include_bytes!("../assets/fonts/GeistMono-Medium.ttf"),
            include_bytes!("../assets/fonts/GeistSerif-Regular.ttf"),
            include_bytes!("../assets/fonts/Micro5-Regular.ttf"),
        ],
        families: ("Geist", "Geist Mono"),
        scenes: &[
            ("home", |s: &mut Launcher| {
                s.setup = None;
                s.local.mode = None;
            }),
            ("clipboard", |s: &mut Launcher| {
                s.enter_feature_state(FeatureKind::Clipboard, "");
            }),
            ("snippets", |s: &mut Launcher| {
                s.enter_feature_state(FeatureKind::Snippets, "");
            }),
            ("scripts", |s: &mut Launcher| {
                s.enter_feature_state(FeatureKind::Scripts, "");
            }),
            ("windows", |s: &mut Launcher| {
                s.enter_feature_state(FeatureKind::Windows, "");
            }),
            ("extensions", |s: &mut Launcher| {
                s.enter_feature_state(FeatureKind::Extensions, "");
            }),
            ("color", |s: &mut Launcher| {
                s.setup = None;
                s.query = rune::TextEdit::new("color #ff6600");
                s.on_query_changed(&mut Tx::default());
            }),
            ("calculator", |s: &mut Launcher| {
                s.setup = None;
                s.query = rune::TextEdit::new("= 10 km to mi");
                s.on_query_changed(&mut Tx::default());
            }),
            ("window-management", |s: &mut Launcher| {
                s.setup = None;
                s.query = rune::TextEdit::new("window management ");
                s.on_query_changed(&mut Tx::default());
            }),
            ("window-settings", |s: &mut Launcher| {
                s.setup = None;
                s.open_window_editor(
                    crate::window_editor::EditorKind::Settings,
                    &mut Tx::default(),
                );
            }),
            ("window-preset", |s: &mut Launcher| {
                s.setup = None;
                s.open_window_editor(
                    crate::window_editor::EditorKind::Preset(None),
                    &mut Tx::default(),
                );
            }),
            ("snippet-form", |s: &mut Launcher| {
                s.setup = None;
                s.enter_feature_state(FeatureKind::Snippets, "");
                s.form_begin_new(true);
            }),
            ("script-form", |s: &mut Launcher| {
                s.setup = None;
                s.enter_feature_state(FeatureKind::Scripts, "");
                s.form_begin_new(false);
            }),
            ("snippet-actions", |s: &mut Launcher| {
                s.setup = None;
                s.enter_feature_state(FeatureKind::Snippets, "");
                crate::input::toggle_actions(s, &mut Tx::default());
            }),
            ("actions", |s: &mut Launcher| {
                s.setup = None;
                s.query = rune::TextEdit::new("notepad");
                s.on_query_changed(&mut Tx::default());
                crate::input::toggle_actions(s, &mut Tx::default());
            }),
        ],
        poll: Some(Launcher::poll),
        on_key: Some(crate::input::on_key),
        ..rune::AppSpec::new(
            "ansa",
            (
                WIDTH + 2.0 * theme::SHELL_MARGIN,
                home::EXPANDED_HEIGHT + 2.0 * theme::SHELL_MARGIN,
            ),
            || unreachable!("Launcher is initialized with App::init"),
            crate::views::launcher::view,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch_args(data_dir: PathBuf, overridden: bool) -> LaunchArgs {
        LaunchArgs {
            data_dir,
            data_dir_overridden: overridden,
            demo: false,
            light: false,
            glass: true,
            startup_smoke: false,
            interaction_smoke: false,
            a11y_fixture: false,
            setup_requested: false,
            fixture_run: false,
        }
    }

    #[test]
    fn default_launch_keeps_the_stable_instance_id() {
        let args = launch_args(
            PathBuf::from(r"C:\Users\test\AppData\Local\Ansa\alpha"),
            false,
        );
        assert_eq!(instance_id_for(&args), "dev.ansa.launcher");
    }

    #[test]
    fn profile_override_gets_a_distinct_stable_instance_id() {
        let root = tempfile::tempdir().unwrap();
        let first = root.path().join("first");
        let second = root.path().join("second");
        let default = root.path().join("default");
        let id = profile_instance_id(&first, &default);
        assert!(id.starts_with("dev.ansa.launcher."));
        assert_eq!(id, profile_instance_id(&first, &default));
        assert_ne!(id, profile_instance_id(&second, &default));
    }

    #[test]
    fn fresh_profile_keeps_the_same_channel_after_directory_creation() {
        let root = tempfile::tempdir().unwrap();
        let fresh = root.path().join("fresh-profile");
        let default = root.path().join("default");
        assert!(!fresh.exists());
        let cold = profile_instance_id(&fresh, &default);
        assert!(fresh.exists());
        let warm = profile_instance_id(&fresh, &default);
        assert_eq!(cold, warm);
        assert!(warm.starts_with("dev.ansa.launcher."));
    }

    #[test]
    fn override_of_the_default_folder_uses_the_default_instance_id() {
        let root = tempfile::tempdir().unwrap();
        let default = root.path().join("default");
        assert_eq!(profile_instance_id(&default, &default), "dev.ansa.launcher");
    }
}
