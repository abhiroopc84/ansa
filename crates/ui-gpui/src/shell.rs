//! Launcher shell: window, focus and the root render tree.
//!
//! This module owns the retained GPUI window and the top-level render.
//! Selection, text editing and command dispatch live in `navigation`,
//! `input` and `dispatch`; feature surfaces live under `views`.

use crate::launcher_view::with_tooltip;
use crate::*;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::list::ListItem;

pub(crate) struct Launcher {
    pub(crate) input: Entity<TextInput>,
    pub(crate) action_input: Entity<TextInput>,
    pub(crate) collection_input: Entity<TextInput>,
    pub(crate) form_inputs: Vec<Entity<TextInput>>,
    pub(crate) _form_subscriptions: Vec<Subscription>,
    pub(crate) panel: Option<ActionPanel>,
    pub(crate) actions_focus: FocusHandle,
    pub(crate) engine: Engine,
    pub(crate) home: crate::home::Home,
    pub(crate) item_hotkeys: crate::item_hotkeys::ItemHotkeys,
    /// Command providers used by the launcher's search path. The catalog
    /// provider is kept in lock-step with [`Launcher::engine`].
    pub(crate) registry: ansa_alpha::FeatureRegistry,
    pub(crate) scroll: UniformListScrollHandle,
    pub(crate) collection_scroll: gpui::ScrollHandle,
    pub(crate) editor_scroll: gpui::ScrollHandle,
    pub(crate) script_output_scroll: gpui::ScrollHandle,
    pub(crate) status: String,
    #[cfg(feature = "upstream-candidate")]
    pub(crate) selection_announcement: Option<String>,
    pub(crate) detail: Option<String>,
    #[cfg(windows)]
    pub(crate) hotkey: Option<ansa_platform_api::hotkey::HotkeyRegistration>,
    /// True while the Windows-key tap watcher task is running.
    #[cfg(windows)]
    pub(crate) win_tap_watching: bool,
    #[cfg(not(windows))]
    pub(crate) native_host: native_host::NativeHost,
    #[cfg(windows)]
    pub(crate) hotkey_notice: Option<String>,
    /// Whether the launcher is presented. Linux keeps the retained window
    /// visible on backends that cannot observe native mapping.
    pub(crate) visible: bool,
    pub(crate) glass: bool,
    #[cfg(target_os = "macos")]
    pub(crate) glass_request: MacGlassRequest,
    pub(crate) light: bool,
    #[cfg(target_os = "windows")]
    pub(crate) backdrop: Option<ansa_platform_windows::LauncherBackdrop>,
    pub(crate) appearance_notice: Option<String>,
    #[cfg(target_os = "windows")]
    pub(crate) native_shape: Option<(i32, i32, i32, i32)>,
    #[cfg(windows)]
    pub(crate) native_handle: Option<isize>,
    #[cfg(windows)]
    pub(crate) previous_target: Option<ansa_platform_windows::FocusTarget>,
    pub(crate) catalog_refresh: ansa_core::refresh::RefreshGate,
    pub(crate) driver: Option<ansa_alpha::DailyDriver>,
    pub(crate) data_dir: PathBuf,
    pub(crate) storage_error: Option<String>,
    pub(crate) catalog_skipped: Vec<ansa_alpha::SkippedQuicklink>,
    pub(crate) catalog_warning: Option<String>,
    pub(crate) icon_sources: std::collections::BTreeMap<CommandId, String>,
    #[cfg(not(windows))]
    pub(crate) host_capabilities: Option<ansa_platform_api::HostCapabilities>,
    #[cfg(not(windows))]
    pub(crate) catalog_generation: Option<u64>,
    #[cfg(not(windows))]
    pub(crate) displayed_catalog_generation: Option<u64>,
    /// The exact native entries rendered by the current catalog generation.
    /// Execution uses their selection tokens, not a rediscovered path and ID.
    pub(crate) native_entries: Vec<AppEntry>,
    pub(crate) persisted_settings: Option<daily::PersistedSettings>,
    pub(crate) setup: Option<daily::SetupSession>,
    pub(crate) setup_focus: FocusHandle,
    pub(crate) setup_generation: u64,
    pub(crate) smoke_fixture: bool,
    pub(crate) emoji_query: Option<String>,
    pub(crate) emoji_results: Vec<ansa_alpha::EmojiHit>,
    pub(crate) emoji_selected: usize,
    pub(crate) emoji_error: Option<String>,
    pub(crate) emoji_scroll: UniformListScrollHandle,
    pub(crate) local: crate::feature_mode::LocalFeatures,
    pub(crate) _input_subscription: Subscription,
    /// Per-window activation observer, registered on the first frame.
    #[cfg(target_os = "windows")]
    activation_subscription: Option<Subscription>,
    pub(crate) _action_subscription: Subscription,
    _collection_subscription: Subscription,
    pub(crate) _rejection_subscriptions: Vec<Subscription>,
}

impl Launcher {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        a11y_fixture: bool,
        appearance: InitialAppearance,
        light: bool,
        data_dir: PathBuf,
        smoke_fixture: bool,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = TextInput::new(cx);
            input.set_placeholder("Search apps and commands…", cx);
            input.set_typography(17., 26., cx);
            input
        });
        let action_input = cx.new(|cx| {
            let mut input = TextInput::new(cx);
            input.set_placeholder("Search actions…", cx);
            input.set_typography(13., 20., cx);
            input
        });
        let collection_input = cx.new(|cx| {
            let mut input = TextInput::new(cx);
            input.set_typography(14., 24., cx);
            input
        });
        let glass = appearance.background == WindowBackgroundAppearance::Blurred;
        crate::component_theme::sync(cx, light, glass);
        let theme = Palette::for_window(light, glass).input_theme();
        let collection_theme = Palette::collection(light).collection_input_theme();
        input.update(cx, |input, cx| input.set_theme(theme, cx));
        action_input.update(cx, |input, cx| input.set_theme(theme, cx));
        collection_input.update(cx, |input, cx| input.set_theme(collection_theme, cx));
        let form_inputs: Vec<Entity<TextInput>> = (0..7)
            .map(|index| {
                cx.new(|cx| {
                    let mut input = TextInput::new(cx);
                    input.set_typography(13., 20., cx);
                    if index == 3 {
                        // Covers a complete script argument vector after quoting,
                        // as well as the maximum stored snippet body.
                        input.set_scalar_limit(2 * 32 * 1024 + 3 * ansa_scripts::MAX_ARGS);
                    }
                    input
                })
            })
            .collect();
        for form_input in &form_inputs {
            form_input.update(cx, |input, cx| input.set_theme(collection_theme, cx));
        }
        let form_subscriptions = form_inputs
            .iter()
            .enumerate()
            .map(|(index, form_input)| {
                cx.subscribe(form_input, move |this, _, event: &Changed, cx| {
                    this.on_form_field_changed(index, &event.0, cx);
                })
            })
            .collect();
        #[cfg(feature = "upstream-candidate")]
        action_input.update(cx, |input, cx| {
            input.set_accessibility_label("Search actions", cx);
        });
        compat::focus(window, &input.focus_handle(cx), cx);
        let commands = daily::builtin_commands();
        let engine = Engine::new(commands);
        // Index exactly the engine's de-duplicated catalog so the provider and
        // engine can never disagree about identity or length.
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
        let status = if a11y_fixture {
            format!(
                "{} built-in commands · accessibility fixture",
                engine.catalog().len()
            )
        } else {
            "Discovering applications…".into()
        };
        let subscription =
            cx.subscribe_in(&input, window, |this, _, event: &Changed, window, cx| {
                this.on_input_changed(&event.0, window, cx);
                cx.notify();
            });
        let action_subscription = cx.subscribe(&action_input, |this, _, event: &Changed, cx| {
            if let Some(panel) = &mut this.panel {
                panel.set_query(&event.0);
            } else if this.feature_menu_open() {
                this.filter_feature_actions(&event.0);
            }
            cx.notify();
        });
        let collection_subscription =
            cx.subscribe(&collection_input, |this, _, event: &Changed, cx| {
                this.filter_collection(&event.0);
                cx.notify();
            });
        let rejection_subscriptions = [&input, &action_input, &collection_input]
            .into_iter()
            .map(|input| {
                cx.subscribe(input, |this, _, event: &EditRejected, cx| {
                    this.status = format!("Input not changed: {}", event.message());
                    cx.notify();
                })
            })
            .collect();
        // GPUI exposes activation but no accessibility display-option change
        // notification. Re-evaluate the OS Reduce Transparency state on every
        // activation; retain the requested glass preference separately from the
        // effective opaque fallback.
        #[cfg(target_os = "macos")]
        cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                return;
            }
            let before = (this.glass, this.appearance_notice.clone());
            this.set_glass(this.glass_request, window);
            if before != (this.glass, this.appearance_notice.clone()) {
                cx.notify();
            }
        })
        .detach();
        #[cfg(target_os = "linux")]
        cx.observe_window_activation(window, |this, window, cx| {
            // The window manager applies its map-time placement while
            // activating; reassert the stored anchor as soon as that
            // activation is observed, not on a fixed delay.
            if window.is_window_active() {
                native_host::reanchor_x11(this, window);
                this.sync_launcher_size(window, cx);
            }
        })
        .detach();
        #[cfg(target_os = "linux")]
        cx.observe_window_activation(window, |this, _, cx| {
            if let Ok((visible, _)) = this.native_host.x11_state() {
                this.visible = visible;
                cx.notify();
            }
        })
        .detach();
        let mut launcher = Self {
            input,
            action_input,
            collection_input,
            form_inputs,
            _form_subscriptions: form_subscriptions,
            panel: None,
            actions_focus: cx.focus_handle(),
            engine,
            home: Default::default(),
            item_hotkeys: Default::default(),
            registry,
            collection_scroll: gpui::ScrollHandle::new(),
            editor_scroll: gpui::ScrollHandle::new(),
            script_output_scroll: gpui::ScrollHandle::new(),
            status,
            #[cfg(feature = "upstream-candidate")]
            selection_announcement: None,
            detail: None,
            scroll: UniformListScrollHandle::new(),
            #[cfg(windows)]
            hotkey: None,
            #[cfg(windows)]
            win_tap_watching: false,
            #[cfg(not(windows))]
            native_host: native_host::NativeHost::new(),
            #[cfg(windows)]
            hotkey_notice: None,
            visible: true,
            // Windows enables tint only after its separate native layer attaches.
            glass: appearance.background == WindowBackgroundAppearance::Blurred,
            #[cfg(target_os = "macos")]
            glass_request: MacGlassRequest::new(appearance.requested),
            light,
            #[cfg(target_os = "windows")]
            backdrop: None,
            appearance_notice: appearance.unavailable.map(str::to_owned),
            #[cfg(target_os = "windows")]
            native_shape: None,
            #[cfg(windows)]
            native_handle: native_handle(window),
            #[cfg(windows)]
            previous_target: None,
            catalog_refresh: Default::default(),
            driver: None,
            data_dir,
            storage_error: None,
            catalog_skipped: Vec::new(),
            catalog_warning: None,
            icon_sources: Default::default(),
            #[cfg(not(windows))]
            host_capabilities: None,
            #[cfg(not(windows))]
            catalog_generation: None,
            #[cfg(not(windows))]
            displayed_catalog_generation: None,
            native_entries: Vec::new(),
            persisted_settings: None,
            setup: None,
            setup_focus: cx.focus_handle(),
            setup_generation: 0,
            smoke_fixture,
            emoji_query: None,
            emoji_results: Vec::new(),
            emoji_selected: 0,
            emoji_error: None,
            emoji_scroll: UniformListScrollHandle::new(),
            local: crate::feature_mode::LocalFeatures::default(),
            _input_subscription: subscription,
            #[cfg(target_os = "windows")]
            activation_subscription: None,
            _action_subscription: action_subscription,
            _collection_subscription: collection_subscription,
            _rejection_subscriptions: rejection_subscriptions,
        };
        launcher
            .registry
            .register_provider(ansa_alpha::CatalogSearchProvider::new(
                launcher.engine.catalog().to_vec(),
            ));
        launcher.resync_search();
        launcher
    }

    /// Replaces the catalog in both the provider registry and the engine.
    ///
    /// The two snapshots must move together: ranking comes from the registry,
    /// while selection, execution and the displayed catalog come from the
    /// engine.
    pub(crate) fn replace_catalog(&mut self, commands: Vec<Command>) {
        self.engine.replace_catalog(commands);
        // Rebuild from the engine's de-duplicated snapshot, not the raw input,
        // so provider and engine always index the same commands.
        let snapshot = self.engine.catalog().to_vec();
        self.registry
            .register_provider(ansa_alpha::CatalogSearchProvider::new(snapshot));
        self.resync_search();
    }

    pub(crate) fn toggle_glass(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        #[cfg(windows)]
        if self.appearance_notice.is_none() {
            self.set_glass(!self.glass, window);
        }
        #[cfg(target_os = "macos")]
        self.set_glass(self.glass_request.toggled(), window);
        #[cfg(target_os = "linux")]
        if self.appearance_notice.is_none() {
            let appearance = InitialAppearance::for_linux(!self.glass, linux_wayland());
            window.set_background_appearance(appearance.background);
            self.glass = appearance.background == WindowBackgroundAppearance::Blurred;
        }
        #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
        let _ = window;
        crate::component_theme::sync(cx, self.light, self.glass);
        cx.notify();
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn set_glass(&mut self, enabled: bool, window: &Window) {
        let result = if let Some(backdrop) = &self.backdrop {
            backdrop.set_visible(enabled)
        } else if enabled {
            let (width, height, radius, inset) = launcher_shape(window);
            self.native_handle
                .ok_or_else(|| "Launcher HWND is unavailable".into())
                .and_then(|hwnd| {
                    ansa_platform_windows::LauncherBackdrop::new(hwnd, width, height, radius, inset)
                })
                .map(|backdrop| self.backdrop = Some(backdrop))
        } else {
            Ok(())
        };
        match result {
            Ok(()) => self.glass = enabled,
            Err(error) => self.glass_unavailable(error),
        }
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn set_glass(&mut self, request: MacGlassRequest, window: &Window) {
        // Keep the requested preference even when Reduce Transparency forces
        // the effective surface opaque. Clearing the OS setting later must
        // restore the requested vibrancy, not silently turn glass off.
        self.glass_request = request;
        let appearance = request.evaluate(macos_reduce_transparency());
        window.set_background_appearance(appearance.background);
        self.glass = appearance.background == WindowBackgroundAppearance::Blurred;
        self.appearance_notice = appearance.unavailable.map(str::to_owned);
    }

    #[cfg(target_os = "windows")]
    pub(crate) fn glass_unavailable(&mut self, error: String) {
        self.glass = false;
        self.backdrop = None;
        eprintln!("Launcher frosted glass unavailable: {error}");
        self.appearance_notice = Some(error);
    }

    pub(crate) fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        self.light = !self.light;
        crate::component_theme::sync(cx, self.light, self.glass);
        let theme = Palette::for_window(self.light, self.glass).input_theme();
        self.input
            .update(cx, |input, cx| input.set_theme(theme, cx));
        self.action_input
            .update(cx, |input, cx| input.set_theme(theme, cx));
        self.collection_input.update(cx, |input, cx| {
            input.set_theme(Palette::collection(self.light).collection_input_theme(), cx)
        });
        for input in &self.form_inputs {
            input.update(cx, |input, cx| {
                input.set_theme(Palette::collection(self.light).collection_input_theme(), cx)
            });
        }
        cx.notify();
    }
}

impl Launcher {
    #[cfg(windows)]
    pub(crate) fn dismiss(&mut self, restore: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.dismissal_blocked(cx) {
            return;
        }
        if self.hotkey_registered() {
            if let Some(handle) = self.native_handle {
                let result = if restore {
                    ansa_platform_windows::dismiss_launcher(handle, self.previous_target.as_ref())
                        .map(|outcome| match outcome {
                            ansa_platform_windows::FocusRestoreOutcome::Restored => {}
                            ansa_platform_windows::FocusRestoreOutcome::Skipped { reason }
                            | ansa_platform_windows::FocusRestoreOutcome::Denied { reason } => {
                                self.status = reason
                            }
                        })
                } else {
                    ansa_platform_windows::set_launcher_visible(handle, false)
                };
                match result {
                    Ok(()) => {
                        self.visible = false;
                        self.engine.hide_root();
                        self.close_actions(window, cx);
                        self.on_launcher_hidden(window, cx);
                        self.previous_target = None;
                        self.local.insertion_target = None;
                    }
                    Err(error) => self.status = format!("Cannot hide launcher: {error}"),
                }
            }
        } else {
            self.status = "Global summon unavailable — use the window or Ctrl+Q to quit".into();
        }
        cx.notify();
    }
}

impl Launcher {
    #[cfg(target_os = "linux")]
    pub(crate) fn dismiss_x11(
        &mut self,
        restore: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.dismissal_blocked(cx) {
            return Err("Finish the current input or dialog first".into());
        }
        let (mut visible, active) = self.native_host.x11_state()?;
        if visible {
            window.minimize_window();
            // GPUI sends ICCCM WM_CHANGE_STATE; Openbox and other WMs
            // acknowledge it by unmapping the managed client.
            // A loaded window manager can take a moment to acknowledge the
            // ICCCM minimize; keep the wait bounded but not racy.
            let deadline = std::time::Instant::now() + std::time::Duration::from_millis(750);
            loop {
                (visible, _) = self.native_host.x11_state()?;
                self.visible = visible;
                if !visible {
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    return Err("the window manager did not minimize ANSA".into());
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        self.visible = false;
        self.native_host.clear_focus();
        self.engine.hide_root();
        self.close_actions(window, cx);
        self.on_launcher_hidden(window, cx);
        self.local.insertion_target = None;
        let target = self.local.x11_placement_target.take();
        if restore
            && active
            && let Some(target) = target
        {
            use ansa_platform_api::window::{
                WindowOutcome,
                management::{Operation, apply_x11_placement},
            };
            if !matches!(
                apply_x11_placement(&target, Operation::Focus),
                Ok(WindowOutcome::Applied)
            ) {
                self.status = "Previous X11 window focus was not restored".into();
            }
        }
        cx.notify();
        Ok(())
    }

    #[cfg(not(windows))]
    pub(crate) fn dismiss(&mut self, escape: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.dismissal_blocked(cx) {
            return;
        }
        #[cfg(target_os = "linux")]
        if self.native_host.lifecycle.backend == ansa_platform_api::host_lifecycle::HostBackend::X11
        {
            if let Err(error) = self.dismiss_x11(escape, window, cx) {
                self.status = format!("Cannot hide launcher: {error}");
                cx.notify();
            }
            return;
        }
        #[cfg(target_os = "macos")]
        if self.hotkey_registered() && self.native_host.lifecycle.can_hide_retained() {
            match self.native_host.set_macos_visible(window, false) {
                Ok(()) => {
                    self.visible = false;
                    self.engine.hide_root();
                    self.close_actions(window, cx);
                    self.on_launcher_hidden(window, cx);
                    self.local.insertion_target = None;
                    // AppKit decides what receives focus next. Hiding the
                    // window does not establish a verified focus restoration.
                    self.native_host.clear_focus();
                }
                Err(error) => self.status = format!("Cannot hide launcher: {error}"),
            }
            cx.notify();
            return;
        }
        #[cfg(not(target_os = "macos"))]
        let _ = window;
        // Leave the current desktop window usable unless there is a verified
        // hide/show route. A successful external handoff keeps its own status.
        if escape {
            self.status = self.native_host.dismiss_fallback().to_owned();
            cx.notify();
        }
    }
}

impl Launcher {
    /// Compact facts for the settings page.
    ///
    /// The long capability essay that used to live under the preferences now
    /// belongs to the About command; the settings page shows one short, true
    /// value per line.
    pub(crate) fn settings_summary(&self) -> crate::home::SettingsSummary {
        #[cfg(windows)]
        let applications = {
            let total = self.native_entries.len();
            let broken = self
                .native_entries
                .iter()
                .filter(|app| app.broken.is_some())
                .count();
            match (total, broken) {
                (0, _) => "None discovered".to_owned(),
                (total, 0) => format!("{total} available"),
                (total, broken) => format!("{total} · {broken} broken"),
            }
        };
        #[cfg(not(windows))]
        let applications = match &self.host_capabilities {
            Some(host) => format!("{} · {}", host.adapter, host.application_catalog),
            None => "Not probed".to_owned(),
        };
        #[cfg(windows)]
        let summon = self.summon_label();
        #[cfg(not(windows))]
        let summon = self
            .native_host
            .summon_detail()
            .split(['.', '\u{2014}'])
            .next()
            .unwrap_or("Ctrl+Space")
            .trim()
            .to_owned();
        let appearance = match (self.glass, self.light) {
            (true, true) => "Glass · Light",
            (true, false) => "Glass · Dark",
            (false, true) => "Solid · Light",
            (false, false) => "Solid · Dark",
        };
        let vault = match self
            .driver
            .as_ref()
            .and_then(|driver| driver.vault_status())
        {
            Some(status) => format!("{:?} · {:?}", status.mode, status.state),
            None => "Unavailable".to_owned(),
        };
        let storage = match (&self.driver, &self.storage_error) {
            (_, Some(_)) => "Unavailable".to_owned(),
            (Some(driver), None) => format!("Open · schema v{}", driver.schema_version()),
            (None, None) => "Opening".to_owned(),
        };
        crate::home::SettingsSummary {
            applications,
            summon,
            appearance: appearance.to_owned(),
            vault,
            storage,
        }
    }

    pub(crate) fn open_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        self.panel = None;
        self.engine.close_actions();
        self.action_input
            .update(cx, |input, cx| input.clear(window, cx));
        self.detail = None;
        let onboarding = if let Some(driver) = self.driver.as_ref() {
            driver.onboarding()
        } else if self.smoke_fixture {
            // Interaction smoke never opens storage. A fresh in-memory model
            // keeps the keyboard journey testable without touching a profile.
            ansa_onboarding::Onboarding::fresh(ansa_onboarding::MemoryStore::new())
        } else {
            self.status = match &self.storage_error {
                Some(error) => daily::storage_recovery(&self.data_dir, error),
                None => "Storage is still opening — try Start Setup again in a moment.".into(),
            };
            cx.notify();
            return;
        };
        self.setup_generation = self.setup_generation.wrapping_add(1);
        let mut setup = daily::SetupSession::new(onboarding);
        setup.candidate =
            ansa_onboarding::Shortcut::parse(&self.summon_label()).unwrap_or_default();
        self.setup = Some(setup);
        compat::focus(window, &self.setup_focus, cx);
        cx.notify();
    }

    pub(crate) fn close_setup(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        crate::recorder::stop();
        self.setup_generation = self.setup_generation.wrapping_add(1);
        self.setup = None;
        compat::focus(window, &self.input.focus_handle(cx), cx);
        cx.notify();
    }

    pub(crate) fn setup_hotkey_probe(&self) -> daily::HotkeyProbe {
        #[cfg(windows)]
        return daily::HotkeyProbe::new(
            self.hotkey_registered(),
            self.hotkey_notice
                .clone()
                .unwrap_or_else(|| "Shortcut registration did not succeed".into()),
        );
        #[cfg(not(windows))]
        daily::HotkeyProbe::from_outcome(self.native_host.shortcut_probe())
    }

    pub(crate) fn hotkey_registered(&self) -> bool {
        #[cfg(windows)]
        return self
            .hotkey
            .as_ref()
            .is_some_and(|r| r.status() == ansa_platform_api::hotkey::HotkeyStatus::Registered);
        #[cfg(not(windows))]
        self.native_host.hotkey_registered()
    }

    pub(crate) fn setup_move_focus(
        &mut self,
        forward: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing(cx) || self.setup.is_none() {
            return;
        }
        if let Some(setup) = self.setup.as_mut() {
            setup.focus_next(forward);
        }
        compat::focus(window, &self.setup_focus, cx);
        cx.notify();
    }

    /// Shows the launcher for `target`, or hides it when it already has focus.
    /// The global shortcut and a bare Windows-key tap both land here, so their
    /// toggle semantics can never drift apart.
    #[cfg(windows)]
    pub(crate) fn summon_or_dismiss(
        &mut self,
        target: Option<ansa_platform_windows::FocusTarget>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.visible
            && self
                .native_handle
                .is_some_and(ansa_platform_windows::launcher_is_foreground)
        {
            self.dismiss(true, window, cx);
            return;
        }
        self.local.invocation = self.local.invocation.wrapping_add(1);
        self.local.insertion_target = target.as_ref().map(|target| {
            ansa_platform_windows::insertion_target_from_focus(target, self.local.invocation)
        });
        self.previous_target = target;
        self.on_launcher_summon(window, cx);
        self.place_windows_launcher();
        if let Some(handle) = self.native_handle
            && let Err(error) = ansa_platform_windows::set_launcher_visible(handle, true)
        {
            self.status = format!("Activation needs attention: {error}");
        }
        self.visible = true;
        if let Some(notice) = self
            .local
            .window_notice
            .take()
            .or_else(|| self.local.window_config.take_hotkey_feedback())
        {
            self.notify_collection(notice, cx);
        }
        window.activate_window();
        self.restore_launcher_focus(window, cx);
        cx.notify();
    }

    /// Keeps the Windows-key detector in step with the preference: installed
    /// and drained while enabled, released back to the shell when not. Cheap to
    /// call on any frame — every branch that has nothing to do returns at once.
    #[cfg(windows)]
    pub(crate) fn sync_win_tap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.home.preferences.bare_win && !self.smoke_fixture;
        if !wanted {
            if self.win_tap_watching || crate::bare_win::active() {
                crate::bare_win::stop();
                self.win_tap_watching = false;
            }
            return;
        }
        if self.win_tap_watching && crate::bare_win::active() {
            return;
        }
        if let Err(error) = crate::bare_win::start() {
            self.status = format!("Windows key tap unavailable: {error}");
            return;
        }
        if self.win_tap_watching {
            return;
        }
        self.win_tap_watching = true;
        cx.spawn_in(window, async move |this, cx| {
            let mut failures = 0_u32;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(25))
                    .await;
                match this.update_in(cx, |this, window, cx| {
                    this.drain_win_taps(window, cx);
                    crate::bare_win::active() && this.home.preferences.bare_win
                }) {
                    Ok(true) => failures = 0,
                    Ok(false) => {
                        crate::bare_win::stop();
                        let _ = this.update(cx, |this, _| this.win_tap_watching = false);
                        break;
                    }
                    // A window that is mid-update is not a reason to stop
                    // watching: a hidden launcher has to stay summonable.
                    Err(_) => {
                        failures += 1;
                        if failures > 40 {
                            crate::bare_win::stop();
                            let _ = this.update(cx, |this, _| this.win_tap_watching = false);
                            break;
                        }
                    }
                }
            }
        })
        .detach();
    }

    /// Turns taps that happened since the last frame into summons.
    #[cfg(windows)]
    fn drain_win_taps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let taps = crate::bare_win::take_taps();
        for _ in 0..taps {
            // Choosing a shortcut must never be interrupted by the old one.
            if self.capture_active_shortcut(cx) {
                break;
            }
            let target = ansa_platform_windows::capture_foreground_target(self.native_handle);
            self.summon_or_dismiss(target, window, cx);
        }
    }

    /// Installs the platform keyboard camera and polls it while recording.
    ///
    /// The camera swallows every key so no other application reacts — the
    /// Windows key included — and the launcher reads the keys back here.
    fn start_key_capture(&mut self, cx: &mut Context<Self>) {
        if crate::recorder::capturing() {
            return;
        }
        if let Err(error) = crate::recorder::start() {
            if let Some(setup) = self.setup.as_mut() {
                setup.set_message(error);
            }
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
                let recording = this
                    .update(cx, |this, cx| this.poll_recorded_keys(cx))
                    .unwrap_or(false);
                if !recording {
                    break;
                }
            }
        })
        .detach();
    }

    /// Applies the keys the camera captured. Returns true while recording.
    fn poll_recorded_keys(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(setup) = self.setup.as_mut() else {
            crate::recorder::stop();
            return false;
        };
        if !setup.recording {
            crate::recorder::stop();
            return false;
        }
        for (event, chord) in crate::recorder::take() {
            match event {
                crate::recorder::Recorded::Escape => {
                    setup.recording = false;
                    setup.set_message("");
                }
                crate::recorder::Recorded::Chord => {
                    if let Some(chord) = chord {
                        setup.record_text(&chord);
                    }
                }
                crate::recorder::Recorded::Unusable => setup.record_unusable(),
            }
            if !setup.recording {
                break;
            }
        }
        if !setup.recording {
            crate::recorder::stop();
        }
        cx.notify();
        self.setup.as_ref().is_some_and(|setup| setup.recording)
    }

    pub(crate) fn setup_activate_focused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx) {
            return;
        }
        let Some(control) = self.setup.as_ref().and_then(daily::SetupSession::focused) else {
            return;
        };
        self.setup_activate_control(control, window, cx);
    }

    /// Runs one setup control from a keyboard activation or a pointer click.
    ///
    /// Every path checks the IME composition guard and then restores focus to
    /// the setup container so the next Tab/Enter/Space stays on the surface.
    pub(crate) fn setup_activate_control(
        &mut self,
        control: daily::SetupControl,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing(cx) {
            return;
        }
        let Some(setup) = &mut self.setup else {
            return;
        };
        if control == daily::SetupControl::Close && setup.back() {
            self.setup_generation = self.setup_generation.wrapping_add(1);
            cx.notify();
            return;
        }
        setup.recording = false;
        let control = if let daily::SetupControl::Preset(chord) = control {
            setup.candidate = chord;
            daily::SetupControl::Continue
        } else {
            control
        };
        if control == daily::SetupControl::Close {
            self.close_setup(window, cx);
            return;
        }

        if control == daily::SetupControl::TestLaunch {
            let candidate = {
                let preferred = self.engine.selected_id();
                daily::find_launch_target(self.engine.catalog(), preferred)
            };
            let Some((id, path)) = candidate else {
                if let Some(setup) = self.setup.as_mut() {
                    setup.set_message(
                        "No application is available for the launch test. Refresh the catalog, then try again.",
                    );
                }
                self.status = self
                    .setup
                    .as_ref()
                    .and_then(daily::SetupSession::message)
                    .unwrap_or_default()
                    .to_owned();
                compat::focus(window, &self.setup_focus, cx);
                cx.notify();
                return;
            };
            let title = self
                .engine
                .catalog()
                .iter()
                .find(|command| command.id == id)
                .map(|command| command.title.clone())
                .unwrap_or_else(|| id.to_string());
            let Some(setup) = self.setup.as_mut() else {
                return;
            };
            setup.focus_control(control);
            setup.set_message(format!("Testing {title}…"));
            self.status = format!("Testing {title}…");
            #[cfg(feature = "upstream-candidate")]
            {
                self.selection_announcement = Some(format!("Testing {title}…"));
            }
            compat::focus(window, &self.setup_focus, cx);
            cx.notify();
            let title_for_task = title.clone();
            let generation = self.setup_generation.wrapping_add(1);
            self.setup_generation = generation;
            let launch = self.application_launcher();
            let id_for_launch = id.clone();
            #[cfg(not(windows))]
            let launch_entry = self
                .native_entries
                .iter()
                .find(|entry| entry.id == id.as_str() && entry.path == path)
                .cloned();
            #[cfg(windows)]
            let launch_entry: Option<AppEntry> = None;
            cx.spawn(async move |this, cx| {
                let (outcome, detail) = cx
                    .background_executor()
                    .spawn(async move {
                        daily::map_launch_outcome(launch(
                            &path,
                            id_for_launch.as_str(),
                            launch_entry.as_ref(),
                        ))
                    })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.setup_generation != generation {
                        return;
                    }
                    let Some(setup) = this.setup.as_mut() else {
                        return;
                    };
                    if setup.onboarding().step() != ansa_onboarding::Step::TryLaunch {
                        return;
                    }
                    let probe = daily::FixedLaunchProbe::new(outcome);
                    setup.test_launch(&title_for_task, id, &probe);
                    let verification = if setup.launch_verified() {
                        "recorded"
                    } else {
                        "not recorded"
                    };
                    setup.set_message(format!(
                        "{title_for_task}: {detail}. Launch verification: {verification}."
                    ));
                    this.status = setup.message().unwrap_or_default().to_owned();
                    #[cfg(feature = "upstream-candidate")]
                    {
                        this.selection_announcement = setup.message().map(str::to_owned);
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        } else {
            if control == daily::SetupControl::Continue
                && let Some(setup) = &self.setup
                && (setup.onboarding().step() == ansa_onboarding::Step::Shortcut
                    || setup.onboarding().status().is_completed())
                && let Err(error) = self.apply_shortcut(setup.candidate)
            {
                if let Some(setup) = &mut self.setup {
                    setup.set_message(error);
                    setup.focus_control(daily::SetupControl::RecordShortcut);
                }
                cx.notify();
                return;
            }
            let probe = self.setup_hotkey_probe();
            let Some(setup) = self.setup.as_mut() else {
                return;
            };
            setup.focus_control(control);
            match control {
                daily::SetupControl::Continue | daily::SetupControl::Finish => {
                    setup.continue_setup(&probe);
                    if setup.onboarding().status().is_completed() && setup.message().is_none() {
                        self.close_setup(window, cx);
                        self.input.update(cx, |input, cx| input.clear(window, cx));
                        self.status = "Setup complete".into();
                        return;
                    }
                }
                daily::SetupControl::RecordShortcut => {
                    setup.recording = true;
                    setup.set_message("");
                }
                daily::SetupControl::Skip => setup.skip(),
                daily::SetupControl::Reset => {
                    setup.reset();
                    self.setup_generation = self.setup_generation.wrapping_add(1);
                }
                daily::SetupControl::Preset(_)
                | daily::SetupControl::TestLaunch
                | daily::SetupControl::Close => unreachable!(
                    "Test launch and Close are dispatched before the shared setup path"
                ),
            }
        }

        // Recording needs the platform camera: the shell would otherwise keep
        // the Windows key for itself and send the Start menu instead.
        if self.setup.as_ref().is_some_and(|setup| setup.recording) {
            self.start_key_capture(cx);
        }

        if let Some(setup) = self.setup.as_ref() {
            self.status = setup.message().unwrap_or_default().to_owned();
            #[cfg(feature = "upstream-candidate")]
            {
                self.selection_announcement = setup.message().map(str::to_owned);
            }
        }
        compat::focus(window, &self.setup_focus, cx);
        cx.notify();
    }

    pub(crate) fn refresh_catalog(&mut self, cx: &mut Context<Self>) {
        let Some(ticket) = self.catalog_refresh.request() else {
            self.status = "Refresh in progress — one follow-up queued".into();
            cx.notify();
            return;
        };
        self.status = "Refreshing application catalog…".into();
        #[cfg(not(windows))]
        {
            self.catalog_generation = None;
            self.displayed_catalog_generation = None;
        }
        let data_dir = self.data_dir.clone();
        let driver = self.driver.take();
        cx.spawn(async move |this, cx| {
            let (
                driver,
                open_error,
                settings,
                launcher_preferences,
                launcher_history,
                result,
                _native_snapshot,
                _retained_entries,
            ) = cx
                .background_executor()
                .spawn(async move {
                    let (mut driver, open_error) = match driver {
                        Some(driver) => (Some(driver), None),
                        None => match ansa_alpha::DailyDriver::open(&data_dir) {
                            Ok(driver) => (Some(driver), None),
                            Err(error) => (None, Some(error.to_string())),
                        },
                    };
                    let settings = driver.as_ref().map(daily::read_persisted_settings);
                    let launcher_preferences = driver.as_ref().and_then(|driver| {
                        driver
                            .get_setting(ansa_storage::SettingKey::LauncherPreferences)
                            .ok()
                            .flatten()
                    });
                    let launcher_history = driver.as_ref().and_then(|driver| {
                        driver
                            .get_setting(ansa_storage::SettingKey::LauncherHistory)
                            .ok()
                            .flatten()
                    });
                    #[cfg(windows)]
                    let (result, native_snapshot, retained_entries) = {
                        let discovery = ansa_platform_api::discover_applications();
                        let retained = discovery.as_ref().ok().cloned().unwrap_or_default();
                        (
                            daily::refresh_catalog(driver.as_mut(), discovery),
                            (),
                            retained,
                        )
                    };
                    #[cfg(not(windows))]
                    let (result, native_snapshot, retained_entries) = {
                        let (generation, (discovery, capabilities)) =
                            catalog_dispatch::NATIVE_CATALOG.refresh(|| {
                                let capabilities = ansa_platform_api::host_capabilities();
                                (ansa_platform_api::discover_applications(), capabilities)
                            });
                        // Retain the exact entries whose selection tokens were
                        // discovered for this generation. Composition consumes
                        // the discovery result, so clone before it moves.
                        let retained = discovery.as_ref().ok().cloned().unwrap_or_default();
                        (
                            daily::refresh_catalog(driver.as_mut(), discovery),
                            (generation, capabilities),
                            retained,
                        )
                    };
                    (
                        driver,
                        open_error,
                        settings,
                        launcher_preferences,
                        launcher_history,
                        result,
                        native_snapshot,
                        retained_entries,
                    )
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if !this.catalog_refresh.complete(ticket) {
                    return;
                }
                this.driver = driver;
                this.load_launcher_preferences(launcher_preferences, launcher_history);
                #[cfg(windows)]
                this.load_window_settings(cx);
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                this.load_unix_window_settings(cx);
                this.ensure_local_services();
                this.refresh_snippet_mode();
                this.refresh_script_mode();
                // Legacy macOS enumeration can trigger System Events consent.
                // Wait for an explicit Switch Windows action.
                #[cfg(not(target_os = "macos"))]
                this.refresh_windows();
                this.rebuild_feature_providers();
                let icon_sources = _retained_entries
                    .iter()
                    .filter_map(|entry: &AppEntry| {
                        Some((CommandId::new(&entry.id).ok()?, entry.icon_source.clone()?))
                    })
                    .collect();
                #[cfg(not(windows))]
                {
                    this.host_capabilities = Some(_native_snapshot.1);
                    this.catalog_generation = Some(_native_snapshot.0);
                }
                this.native_entries = _retained_entries;
                this.storage_error = open_error.clone();
                this.persisted_settings = settings;
                match result {
                    Ok(load) => {
                        this.icon_sources = icon_sources;
                        let summary = load.summary();
                        let warning = load.warning.clone();
                        this.catalog_skipped = load.skipped;
                        this.catalog_warning = warning.clone();
                        this.replace_catalog(load.commands);
                        this.status = match (&open_error, &warning) {
                            (Some(error), warning) => {
                                let mut status = format!(
                                    "{summary} · {}",
                                    daily::storage_recovery(&this.data_dir, error)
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
                        this.status = match &open_error {
                            Some(open_error) => daily::storage_recovery(&this.data_dir, open_error),
                            None => {
                                format!("Catalog refresh failed (previous catalog kept): {error}")
                            }
                        };
                    }
                }
                if this.catalog_refresh.take_queued() {
                    this.refresh_catalog(cx);
                }
                this.resync_search();
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InitialAppearance {
    pub(crate) background: WindowBackgroundAppearance,
    pub(crate) unavailable: Option<&'static str>,
    /// What the user asked for, before an OS accessibility fallback.
    /// MacGlassRequest consumes this on macOS; tests also inspect it.
    #[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
    pub(crate) requested: bool,
}

impl InitialAppearance {
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn for_linux(glass: bool, wayland: bool) -> Self {
        if !wayland {
            return Self::new(Platform::Linux, glass, false);
        }
        Self {
            background: if glass {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Transparent
            },
            unavailable: None,
            requested: glass,
        }
    }

    pub(crate) fn new(platform: Platform, glass: bool, reduce_transparency: bool) -> Self {
        use WindowBackgroundAppearance::{Blurred, Opaque, Transparent};
        let (background, unavailable) = match platform {
            // Reduce Transparency only makes a requested effect unavailable.
            // A user who chose opaque keeps the ordinary Off state.
            Platform::MacOs if glass && reduce_transparency => {
                (Opaque, Some("macOS Reduce Transparency is enabled"))
            }
            Platform::MacOs if glass => (Blurred, None),
            // Only rounded panel corners are clear, not the opaque themed surface.
            Platform::MacOs => (Transparent, None),
            // Windows uses a premultiplied-alpha DirectComposition swap chain.
            // The launcher paints its own rounded panel and shadow gutter, so the
            // window clear must stay transparent in both solid and glass modes.
            Platform::Windows => (Transparent, None),
            Platform::Linux => (Opaque, Some("Linux glass requires Wayland")),
            Platform::Other => (Opaque, Some("No native blur backend is implemented")),
        };
        Self {
            background,
            unavailable,
            requested: glass,
        }
    }
}

/// The user's requested glass preference, independent of the native effect.
/// GPUI has no macOS accessibility display-option observer, so this state is
/// re-evaluated when the window is activated or the user toggles glass.
#[cfg(any(target_os = "macos", test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MacGlassRequest {
    pub(crate) requested: bool,
}

#[cfg(any(target_os = "macos", test))]
impl MacGlassRequest {
    const fn new(requested: bool) -> Self {
        Self { requested }
    }

    const fn toggled(self) -> Self {
        Self {
            requested: !self.requested,
        }
    }

    pub(crate) fn evaluate(self, reduce_transparency: bool) -> InitialAppearance {
        InitialAppearance::new(Platform::MacOs, self.requested, reduce_transparency)
    }
}

#[cfg(not(target_os = "linux"))]
fn macos_reduce_transparency() -> bool {
    #[cfg(target_os = "macos")]
    return objc2_app_kit::NSWorkspace::sharedWorkspace()
        .accessibilityDisplayShouldReduceTransparency();
    #[cfg(not(target_os = "macos"))]
    false
}

#[cfg(target_os = "linux")]
fn linux_wayland() -> bool {
    gpui::guess_compositor() == "Wayland"
}

fn glass_label(platform: Platform, glass: bool, unavailable: bool) -> &'static str {
    if unavailable {
        "Glass: Unavailable"
    } else if !glass {
        "Glass: Off"
    } else if matches!(platform, Platform::MacOs | Platform::Linux) {
        // GPUI accepts a blur request without confirming the result.
        "Glass: Requested"
    } else {
        "Glass: On"
    }
}

#[cfg(target_os = "windows")]
fn launcher_shape(window: &Window) -> (i32, i32, i32, i32) {
    let viewport = window.viewport_size();
    let scale = window.scale_factor();
    (
        (f32::from(viewport.width) * scale).round() as i32,
        (f32::from(viewport.height) * scale).round() as i32,
        (visual::CORNER_RADIUS * scale).round().clamp(1.0, 256.0) as i32,
        (ansa_platform_windows::LAUNCHER_SHADOW_INSET * scale).round() as i32,
    )
}

impl Render for Launcher {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_item_hotkeys(window, cx);
        #[cfg(windows)]
        self.sync_win_tap(window, cx);
        if self.engine.query().trim().is_empty() && self.home_needs_refresh() {
            self.resync_search();
        }
        let presentation = self.presentation();
        let expanded = presentation == crate::home::Presentation::Expanded;
        // A launcher belongs to the task the user is in: clicking anywhere else has
        // to dismiss it, exactly like Spotlight or Raycast. Scoped to Windows —
        // GPUI's activation state is not a reliable "user clicked away" signal on
        // X11, where the window manager already dismisses on outside clicks.
        #[cfg(target_os = "windows")]
        if self.activation_subscription.is_none() {
            self.activation_subscription =
                Some(cx.observe_window_activation(window, |this, window, cx| {
                    if this.visible && !window.is_window_active() && !this.dismissal_blocked(cx) {
                        this.dismiss(false, window, cx);
                    }
                }));
        }
        if self.visible {
            self.sync_launcher_size(window, cx);
        }
        #[cfg(not(windows))]
        {
            self.displayed_catalog_generation = self.catalog_generation;
        }
        #[cfg(target_os = "windows")]
        if let Some(backdrop) = &self.backdrop {
            let shape @ (width, height, radius, inset) = launcher_shape(window);
            if self.native_shape != Some(shape) {
                self.native_shape = Some(shape);
                if let Err(error) = backdrop.resize(width, height, radius, inset) {
                    self.glass_unavailable(error);
                }
            }
        }
        let collection = matches!(
            self.local.mode,
            Some(
                crate::feature_mode::FeatureMode::Snippets(_)
                    | crate::feature_mode::FeatureMode::Scripts(_)
            )
        );
        let palette = if collection {
            Palette::collection(self.light)
        } else {
            Palette::for_window(self.light, self.glass && !collection)
        };
        let theme = palette.theme;
        let route = route_query(self.engine.query());
        let is_calculator = matches!(route, QueryRoute::Calculator(_));
        let calculation = match &route {
            QueryRoute::Calculator(Ok(value)) => Some(value.format()),
            _ => None,
        };
        let calculation_error = match &route {
            QueryRoute::Calculator(Err(error)) => Some(error.to_string()),
            _ => None,
        };
        let count = self.engine.results().len();
        let is_emoji = self.emoji_query.is_some();
        let emoji_count = self.emoji_results.len();
        let feature = self.local.mode.as_ref();
        let is_feature = feature.is_some();
        let is_clipboard =
            feature.is_some_and(|mode| mode.kind() == crate::feature_mode::FeatureKind::Clipboard);
        let is_snippets =
            feature.is_some_and(|mode| mode.kind() == crate::feature_mode::FeatureKind::Snippets);
        let is_scripts =
            feature.is_some_and(|mode| mode.kind() == crate::feature_mode::FeatureKind::Scripts);
        let feature_label = feature.map_or("", |mode| mode.kind().label());
        let feature_primary = feature.map_or("", |mode| mode.kind().primary_label());
        let feature_rows = feature
            .filter(|mode| matches!(mode, crate::feature_mode::FeatureMode::Windows(_)))
            .map(crate::feature_mode::FeatureMode::rows)
            .unwrap_or_default();
        let feature_count = feature_rows.len();
        let feature_status = feature
            .map(crate::feature_mode::FeatureMode::status)
            .unwrap_or_default();

        #[cfg(windows)]
        let hotkey_notice = self.hotkey_notice.as_deref();
        #[cfg(not(windows))]
        let native_notice = self.native_host.hotkey_notice();
        #[cfg(not(windows))]
        let hotkey_notice = native_notice.as_deref();
        let root_context = if matches!(feature, Some(crate::feature_mode::FeatureMode::Windows(_)))
        {
            &feature_status
        } else if !is_feature
            && !is_emoji
            && !is_calculator
            && self.detail.is_none()
            && self.setup.is_none()
        {
            if self.engine.query().is_empty() {
                "Home"
            } else {
                "Search"
            }
        } else {
            &self.status
        };
        let status_text = match hotkey_notice.filter(|_| self.engine.query().is_empty()) {
            Some(notice) => format!("{notice} · {root_context}"),
            None => root_context.to_owned(),
        };
        #[cfg(feature = "upstream-candidate")]
        let status_text = self.selection_announcement.clone().unwrap_or(status_text);
        let status_text = match &self.appearance_notice {
            Some(notice) => format!("Appearance unavailable: {notice} · {status_text}"),
            None => status_text,
        };
        let status_content = div()
            .text_color(theme.muted_text)
            .truncate()
            .flex_1()
            .child(status_text.clone());
        #[cfg(feature = "upstream-candidate")]
        let status_node = live_status::LiveStatus::new(status_text, status_content);
        #[cfg(not(feature = "upstream-candidate"))]
        let status_node = status_content;
        let back = self.detail.is_some() || self.setup.is_some();
        let show_back = back || self.panel.is_some() || is_calculator || is_emoji || is_feature;
        let search_input = self.feature_search_input();
        let input_focused = search_input.focus_handle(cx).is_focused(window);
        let collection_form = self
            .local
            .form
            .as_ref()
            .filter(|_| is_snippets || is_scripts);
        #[cfg(windows)]
        let show_actions = self.local.window_config.editor.is_none();
        #[cfg(not(windows))]
        let show_actions = true;
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        let window_menu_primary = self.local.window_menu.as_ref().map(|menu| {
            self.window_menu_items()
                .into_iter()
                .nth(menu.selected)
                .map(|(label, _)| label)
        });
        #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
        let window_menu_primary: Option<Option<String>> = None;
        let show_hotkey = !show_back
            && self.engine.query().is_empty()
            && self.hotkey_registered()
            && window.viewport_size().width >= px(900.);
        let search_back = icon_control("search-back", Icon::Back, palette.subtle, palette, cx)
            .on_click(cx.listener(move |this, _, window, cx| {
                #[cfg(windows)]
                if this.close_window_editor(window, cx) {
                    return;
                }
                if this.form_open() {
                    this.cancel_collection_editor(window, cx);
                } else if this.feature_menu_open() {
                    this.close_feature_overlays(window, cx);
                    this.focus_feature_search(window, cx);
                    cx.notify();
                } else if (is_calculator || is_emoji || is_feature) && this.panel.is_none() && !back
                {
                    if !this.is_composing(cx) {
                        this.input.update(cx, |input, cx| input.clear(window, cx));
                        compat::focus(window, &this.input.focus_handle(cx), cx);
                    }
                } else {
                    window.dispatch_action(Box::new(Escape), cx);
                }
            }));
        #[cfg(feature = "upstream-candidate")]
        let search_back = search_back.accessibility_label("Back");
        let primary = if back {
            None
        } else if let Some(panel) = &self.panel {
            panel
                .is_current(&self.engine)
                .then(|| panel.selected())
                .flatten()
                .map(|entry| entry.title.clone())
        } else if let Some(primary) = window_menu_primary {
            primary
        } else if is_feature {
            let scripts_running = matches!(
                feature,
                Some(crate::feature_mode::FeatureMode::Scripts(mode)) if mode.is_running()
            );
            let label = if matches!(feature, Some(crate::feature_mode::FeatureMode::Windows(_))) {
                self.window_action_label().unwrap_or("")
            } else if self.form_open() {
                "Save"
            } else if scripts_running {
                "Cancel"
            } else {
                feature_primary
            };
            (!label.is_empty()).then(|| label.to_owned())
        } else if is_emoji {
            (emoji_count > 0).then(|| "Copy Emoji".into())
        } else if is_calculator {
            calculation.as_ref().map(|_| "Copy Answer".into())
        } else {
            self.engine
                .selected()
                .and_then(|command| result_presentation::command(command).primary)
                .map(str::to_owned)
        };
        let primary_button = primary.map(|label| {
            let button = control("launcher-primary", palette, cx)
                .on_click(cx.listener(|this, _, window, cx| {
                    if this.panel.is_some() {
                        this.execute_panel(None, window, cx);
                    } else {
                        this.execute_primary(window, cx);
                    }
                }))
                .child(label.clone())
                .child(keys(&["↵"], palette));
            #[cfg(feature = "upstream-candidate")]
            let button = button.accessibility_label(label);
            button
        });
        let actions_button = control("actions-button", palette, cx)
            .track_focus(&self.actions_focus)
            .border_1()
            .border_color(if self.actions_focus.is_focused(window) {
                theme.accent
            } else {
                gpui::transparent_black()
            })
            .when(self.panel.is_some(), |el| el.bg(theme.surface_raised))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.is_composing(cx) {
                    return;
                }
                let had_detail = this.detail.take().is_some();
                let had_setup = this.setup.take().is_some();
                if had_setup {
                    this.setup_generation = this.setup_generation.wrapping_add(1);
                }
                if had_detail || had_setup {
                    compat::focus(window, &this.input.focus_handle(cx), cx);
                    cx.notify();
                } else {
                    this.toggle_actions(window, cx);
                }
            }))
            .child(if back { "Back" } else { "Actions" })
            .child(keys(if back { &["Esc"] } else { &["Ctrl", "K"] }, palette));
        #[cfg(feature = "upstream-candidate")]
        let actions_button =
            actions_button.accessibility_label(if self.detail.is_some() || self.setup.is_some() {
                "Back"
            } else {
                "Actions"
            });
        let glass_caption = glass_label(
            Platform::current(),
            self.glass,
            self.appearance_notice.is_some(),
        );
        let appearance_button = icon_control(
            "toggle-glass",
            Icon::Glass,
            if self.glass {
                theme.accent
            } else {
                palette.subtle
            },
            palette,
            cx,
        )
        .when(self.appearance_notice.is_some(), |el| el.opacity(0.45))
        .on_click(cx.listener(|this, _, window, cx| this.toggle_glass(window, cx)));
        let appearance_button = with_tooltip(appearance_button, glass_caption);
        #[cfg(feature = "upstream-candidate")]
        let appearance_button =
            appearance_button.accessibility_label(if self.appearance_notice.is_some() {
                "Glass unavailable"
            } else if self.glass {
                "Disable glass appearance"
            } else {
                "Enable glass appearance"
            });
        let theme_caption = if self.light {
            "Switch to dark theme"
        } else {
            "Switch to light theme"
        };
        let theme_button = icon_control("toggle-theme", Icon::Theme, palette.subtle, palette, cx)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx)));
        let theme_button = with_tooltip(theme_button, theme_caption);
        #[cfg(feature = "upstream-candidate")]
        let theme_button = theme_button.accessibility_label(if self.light {
            "Switch to dark theme"
        } else {
            "Switch to light theme"
        });
        let panel = div()
            .key_context(if self.recording_shortcut() {
                "RecordShortcut"
            } else {
                "Launcher"
            })
            .relative()
            .size_full()
            .flex()
            .flex_col()
            // The fill and any elevation use this same rounded silhouette.
            .rounded(px(visual::CORNER_RADIUS))
            .bg(theme.window_background(self.glass && !collection))
            .text_color(theme.text)
            .font_family(visual::SANS)
            .text_size(px(14.))
            .line_height(px(21.))
            .on_action(cx.listener(|this, _: &Next, _, cx| this.navigate(1, cx)))
            .on_action(cx.listener(|this, _: &Previous, _, cx| this.navigate(-1, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.navigate(7, cx)))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.navigate(-7, cx)))
            .on_action(cx.listener(|this, _: &First, _, cx| this.navigate_first(cx)))
            .on_action(cx.listener(|this, _: &Last, _, cx| this.navigate_last(cx)))
            .on_action(cx.listener(|this, _: &Execute, window, cx| this.execute(window, cx)))
            .on_action(
                cx.listener(|this, _: &SaveCollection, window, cx| this.save_form(window, cx)),
            )
            .on_action(cx.listener(|this, _: &BrowsePath, window, cx| {
                for index in [2, 4] {
                    if this.form_inputs[index].focus_handle(cx).is_focused(window) {
                        this.pick_script_path(index, window, cx);
                        break;
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &RemoveTag, window, cx| {
                this.remove_editor_tag(None, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CopyTarget, window, cx| {
                if this.panel.is_some() {
                    this.execute_panel(Some(ActionId::CopyTarget), window, cx);
                } else {
                    this.copy_target(window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Actions, window, cx| this.toggle_actions(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleHome, window, cx| this.toggle_home(window, cx)))
            .on_action(
                cx.listener(|this, _: &ToggleGlass, window, cx| this.toggle_glass(window, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleTheme, _, cx| this.toggle_theme(cx)))
            .on_action(cx.listener(|this, _: &TabNext, window, cx| {
                this.tab_focus(true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &TabPrevious, window, cx| {
                this.tab_focus(false, window, cx);
            }))
            .on_action(cx.listener(|this, _: &SetupActivate, window, cx| {
                this.setup_activate_focused(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                this.on_escape(window, cx);
            }))
            .on_action(
                cx.listener(|this, _: &Quit, window, cx| {
                    this.request_editor_exit(true, window, cx)
                }),
            );
        let panel = if let Some(setup) = &self.setup {
            panel.child(self.setup_surface(setup, cx))
        } else {
            panel
            .child(
                div()
                    .h(px(if collection { 52. } else { crate::home::HEADER_HEIGHT }))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(16.))
                    // A divider separates content, not the window from the desktop.
                    // In search-only mode a full-width line crosses the bottom arcs.
                    .when(presentation != crate::home::Presentation::SearchOnly, |el| {
                        el.border_b_1().border_color(palette.line)
                    })
                    .when(collection, |el| el.px_5().gap_3())
                    .when(show_back, |el| el.child(search_back))
                    .when(!show_back, |el| {
                        el.child(icon(
                            Icon::Search,
                            18.,
                            if input_focused {
                                palette.accent_text
                            } else {
                                palette.subtle
                            },
                        ))
                    })
                    .when_else(collection_form.is_some(), |el| {
                        el.child(div().text_size(px(15.)).font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(collection_form.map_or("", |form| form.title())))
                    }, |el| {
                        el.child(div().flex_1().min_w_0().when(is_calculator, |el| el.font_family(visual::MONO)).child(search_input.clone()))
                    })
                    .when(is_clipboard, |el| {
                        el.child(clipboard_surface::header_dropdown(self, palette, cx))
                    })
                    .when(show_hotkey && expanded, |el| el.child(keys(&self.summon_label().split('+').collect::<Vec<_>>(), palette)))
                    .when(!show_back && self.engine.query().is_empty(), |el| {
                        el.child(self.presentation_control(expanded, palette, cx))
                    }),
            )
            .when(presentation == crate::home::Presentation::FavoritesStrip, |el| {
                el.child(self.compact_favorites(palette, window, cx))
            })
            .when(
                (self.detail.is_some() && !self.is_launcher_settings())
                    || is_emoji
                    || is_calculator,
                |el| el.child(
                div()
                    .px_5()
                    .py_3()
                    .flex()
                    .justify_between()
                    .text_xs()
                    .text_color(theme.muted_text)
                    .child(if self.detail.is_some() {
                        "COMMAND DETAILS"
                    } else if is_feature {
                        feature_label
                    } else if is_emoji {
                        "EMOJI"
                    } else if is_calculator {
                        "CALCULATOR"
                    } else if self.engine.query().is_empty() {
                        "YOUR APPLICATIONS & COMMANDS"
                    } else {
                        "SEARCH RESULTS"
                    })
                    .child(if self.detail.is_some() {
                        "Esc to go back".into()
                    } else if is_feature {
                        format!("{feature_count} row(s) · {}", feature_status)
                    } else if is_emoji {
                        format!("{emoji_count} emoji · Enter copies · paste manually")
                    } else if is_calculator {
                        "Local · arithmetic and bounded units".into()
                    } else {
                        format!("{count} results")
                    }),
            ))
            .when(
                expanded && !collection && self.setup.is_none() && !self.engine.query().is_empty()
                    && (!self.catalog_skipped.is_empty() || self.catalog_warning.is_some()),
                |el| {
                    let text = match (
                        self.catalog_warning.as_deref(),
                        daily::skipped_warning(&self.catalog_skipped),
                    ) {
                        (Some(warning), Some(skipped)) => format!("{warning} · {skipped}"),
                        (Some(warning), None) => warning.to_owned(),
                        (None, Some(skipped)) => skipped,
                        (None, None) => String::new(),
                    };
                    el.child(
                        Alert::error("catalog-warning", text)
                            .banner()
                            .flex_none()
                            .border_0()
                            .bg(theme.surface)
                            .px_5()
                            .py_2()
                            .text_size(px(12.))
                            .text_color(theme.danger),
                    )
                },
            )
            .when(expanded, |root| root.child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .when(collection, |el| el.flex().flex_col())

                    .when_some(
                         self.detail.clone().filter(|_| self.setup.is_none()),
                         |el, detail| {
                         if self.is_launcher_settings() {
                             return el.child(self.launcher_settings(&self.settings_summary(), palette, cx));
                         }
                        #[cfg(feature = "upstream-candidate")]
                        let heading = detail
                            .lines()
                            .next()
                            .unwrap_or("Command details")
                            .to_owned();
                        let document = div()
                            .id("details")
                            .size_full()
                            .overflow_y_scroll()
                            .px_6()
                            .py_3()
                            .line_height(px(26.))
                            .child(
                                div()
                                    .font_family(visual::SERIF)
                                    .text_size(px(22.))
                                    .child(detail.lines().next().unwrap_or("Command details").to_owned()),
                            )
                            .child(detail.lines().skip(1).collect::<Vec<_>>().join("\n"));
                        #[cfg(feature = "upstream-candidate")]
                        let document = document.role(Role::Document).aria_label(heading);
                        el.child(document)
                    })
                    .when(
                        self.setup.is_none()
                            && !is_emoji
                            && self.detail.is_none()
                            && calculation.is_some(),
                        |el| {
                        let value = calculation.unwrap_or_default();
                        let result = div()
                            .font_family(visual::MONO)
                            .text_size(px(48.))
                            .text_color(theme.accent)
                            .child(value.clone());
                        #[cfg(feature = "upstream-candidate")]
                        let result = result
                            .id("calculator-result")
                            .role(Role::Label)
                            .aria_label(format!("Result: {value}"))
                            .aria_value(value);
                        el.child(
                            div()
                                .size_full()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .items_center()
                                .gap_4()
                                .child(
                                    div()
                                        .text_color(theme.muted_text)
                                        .child(self.engine.query().to_string()),
                                )
                                .child(result)
                                 .child(div().text_color(theme.muted_text).child("↵  Copy result")),
                         )
                     })
                    .when_some(
                        calculation_error.filter(|_| {
                            self.detail.is_none() && self.setup.is_none() && !is_emoji
                        }),
                        |el, error| {
                        let alert = Alert::error(
                            "calculator-error",
                            format!(
                                "{error} · Use numbers, + − * / ^ % and parentheses. Type = before units or constants. Enter will not launch a command."
                            ),
                        )
                        .title("Cannot calculate")
                        .large()
                        .max_w(px(480.));
                        el.child(
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .px_6()
                                .child(alert),
                        )
                    })
                    .when(is_clipboard, |el| {
                        el.child(clipboard_surface::body(self, palette, window, cx))
                    })
                    .when(collection_form.is_some(), |el| {
                        el.child(collection_editor::render(self, window, palette, cx))
                    })
                    .when(is_snippets && collection_form.is_none(), |el| {
                        el.child(snippet_surface::body(self, palette, cx))
                    })
                    .when(is_scripts && collection_form.is_none(), |el| {
                        el.child(script_surface::body(self, palette, cx))
                    })
                    .when_some(self.local.collection_notice.as_ref().filter(|_| collection_form.is_none()), |el, notice| {
                        el.child(
                            div()
                                .absolute()
                                .left(px(16.))
                                .bottom(px(12.))
                                .max_w(px(380.))
                                .child(
                                    Alert::info("collection-notice", notice.clone())
                                        .small()
                                        .rounded(px(7.))
                                        .border_1()
                                        .border_color(palette.line)
                                        .bg(palette.footer)
                                        .text_size(px(12.))
                                        .text_color(palette.subtle),
                                ),
                        )
                    })
                    .when(is_feature && !is_clipboard && !is_snippets && !is_scripts, |el| {
                        if let Some(crate::feature_mode::FeatureMode::Windows(mode)) = feature {
                            #[cfg(windows)]
                            if let Some(editor) = &self.local.window_config.editor {
                                return el.child(crate::window_editor::render(self, editor, palette, window, cx));
                            }
                            let body = el.child(crate::window_surface::body(self, mode, palette, window, cx));
                            #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
                            return body
                                .when_some(self.local.window_menu.as_ref(), |el, menu| {
                                    el.child(crate::window_surface::panel(self, menu, palette, cx))
                                });
                            #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
                            return body;
                        }
                        el
                    })
                    .when(!is_feature, |el| {
                        #[cfg(target_os = "linux")]
                        let el = el.when_some(self.local.window_menu.as_ref(), |el, menu| {
                            el.child(crate::window_surface::panel(self, menu, palette, cx))
                        });
                        el
                    })
                    .when(
                        self.detail.is_none()
                            && self.setup.is_none()
                            && !is_emoji
                            && !is_feature
                            && !is_calculator
                            && count == 0 && !self.engine.query().trim().is_empty(),
                        |el| el.child(empty_state(Icon::Empty, "No results found", "Try a different search or type an expression to calculate.", palette)),
                    )
                    .when(
                        self.detail.is_none()
                            && self.setup.is_none()
                            && !is_emoji
                            && !is_feature
                            && !is_calculator
                            && count > 0,
                        |el| el.child(self.render_results(palette, cx)),
                    )
                    .when(self.setup.is_none() && is_emoji, |el| {
                        if let Some(error) = &self.emoji_error {
                            let alert = Alert::error("emoji-error", error.clone())
                                .title("Emoji search failed")
                                .large()
                                .max_w(px(480.));
                            el.child(
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .px_6()
                                    .child(alert),
                            )
                        } else if self.emoji_results.is_empty() {
                            el.child(empty_state(
                                Icon::Empty,
                                "No emoji matched",
                                "Try emoji smile, emoji heart, or type emoji alone to browse.",
                                palette,
                            ))
                        } else {
                            let list = uniform_list(
                                "emoji-results",
                                emoji_count,
                                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                                    let theme = Palette::for_window(this.light, this.glass).theme;
                                    range
                                        .map(|index| {
                                            let hit = &this.emoji_results[index];
                                            let selected = this.emoji_selected == index;
                                            let grapheme = hit.grapheme.clone();
                                            let name = hit.name.clone();
                                            let accessible_name = hit.accessible_name.clone();
                                            let row_id =
                                                SharedString::from(format!("emoji-row:{index}"));
                                            let body_id =
                                                SharedString::from(format!("emoji-body:{index}"));
                                            let body = ListItem::new(body_id)
                                                .selected(selected)
                                                .cursor_pointer()
                                                .accessibility_label(accessible_name.clone())
                                                .size_full()
                                                .text_size(px(14.))
                                                .px(px(12.))
                                                .py(px(0.))
                                                .rounded(px(6.))
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        if this.is_composing(cx)
                                                            || this.emoji_query.is_none()
                                                            || index >= this.emoji_results.len()
                                                        {
                                                            return;
                                                        }
                                                        this.emoji_selected = index;
                                                        #[cfg(feature = "upstream-candidate")]
                                                        {
                                                            compat::focus(
                                                                window,
                                                                &this.input.focus_handle(cx),
                                                                cx,
                                                            );
                                                            cx.notify();
                                                        }
                                                        #[cfg(not(feature = "upstream-candidate"))]
                                                        {
                                                            let _ = window;
                                                            this.copy_emoji(cx);
                                                        }
                                                    },
                                                ))
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(12.))
                                                        .child(
                                                            div()
                                                                .w(px(44.))
                                                                .text_size(px(26.))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .child(grapheme),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .flex()
                                                                .flex_col()
                                                                .child(div().truncate().child(name))
                                                                .child(
                                                                    div()
                                                                        .text_xs()
                                                                        .text_color(theme.muted_text)
                                                                        .truncate()
                                                                        .child(accessible_name.clone()),
                                                                ),
                                                        )
                                                        .when(selected, |el| {
                                                            el.child(
                                                                div()
                                                                    .text_color(theme.muted_text)
                                                                    .child("↵ copy"),
                                                            )
                                                        }),
                                                );
                                            div()
                                                .id(row_id)
                                                .h(px(56.))
                                                .px_3()
                                                .py_1()
                                                .child(body)
                                        })
                                        .collect::<Vec<_>>()
                                }),
                            );
                            #[cfg(feature = "upstream-candidate")]
                            let list = list.track_scroll(&self.emoji_scroll);
                            #[cfg(not(feature = "upstream-candidate"))]
                            let list = list.track_scroll(self.emoji_scroll.clone());
                            let list = list.size_full();
                            let results = div().id("emoji-list").size_full();
                            #[cfg(feature = "upstream-candidate")]
                            let results = results
                                .role(Role::List)
                                .aria_label("Emoji results")
                                .aria_size_of_set(emoji_count);
                            el.child(results.child(list))
                        }
                    })
                    .when_some(self.panel.as_ref(), |el, panel| el.child(self.actions_panel(panel, palette, window, cx)))
                    .when(self.home.alias_target.is_some(), |el| el.child(self.alias_editor(palette))),
            ))
            .when(is_clipboard, |el| {
                el.child(clipboard_surface::footer(self, palette, cx))
            })
            .when(is_snippets, |el| {
                el.child(snippet_surface::footer(self, palette, cx))
            })
            .when(is_scripts, |el| {
                el.child(script_surface::footer(self, palette, cx))
            })
            .when(expanded && !is_clipboard && !is_snippets && !is_scripts, |el| {
                el.child(
                    div()
                        .h(px(crate::home::FOOTER_HEIGHT))
                        .flex_none()
                        .px_3()
                        // The root surface owns the bottom corners as well.
                        .border_t_1()
                        .border_color(theme.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .text_xs()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .child(visual::logo_mark(18., palette.subtle))
                                .child(status_node)
                                // Appearance utilities stay reachable by mouse
                                // but sit with the identity and context instead
                                // of competing with the primary action.
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_1()
                                        .opacity(0.85)
                                        .child(theme_button)
                                        .child(appearance_button),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .children(primary_button)
                                .when(show_actions, |el| el.child(actions_button)),
                        ),
                )
            })
        };
        #[cfg(target_os = "windows")]
        let panel = visual::with_launcher_shadow(
            // Clicks in the shadow gutter are outside the interactive panel.
            panel.on_mouse_down_out(cx.listener(|this, _, window, cx| {
                if this.visible {
                    this.dismiss(true, window, cx);
                }
            })),
            theme.text,
        );
        panel
    }
}

/// Run the launcher with the platform application built by this crate.
pub fn run() -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if gpui::guess_compositor() == "Wayland" {
        ansa_platform_api::host_lifecycle::check_gpui_wayland().map_err(|reason| {
            let alternative = if std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) {
                " To try XWayland for the UI, use `env -u WAYLAND_DISPLAY \
                 -u WAYLAND_SOCKET XDG_SESSION_TYPE=wayland ansa-desktop`. Wayland \
                 integration can then discover the compositor's default socket."
            } else {
                ""
            };
            format!("ANSA cannot start the GPUI Wayland renderer: {reason}.{alternative}")
        })?;
    }
    run_with_application(gpui_platform::application())
}

pub(crate) const LAUNCHER_APP_ID: &str = "dev.ansa.launcher";

/// Run the launcher inside an already constructed GPUI application.
///
/// `run` builds the platform application via `gpui_platform::application()`;
/// callers with their own platform factory can supply a constructed
/// `Application` through this entry point instead.
pub fn run_with_application(application: Application) -> Result<(), String> {
    let startup_error = std::rc::Rc::new(std::cell::RefCell::new(None));
    let error_for_app = startup_error.clone();
    let a11y_fixture = std::env::args().any(|arg| arg == "--a11y-fixture");
    let glass = !std::env::args().any(|arg| arg == "--opaque");
    let light = std::env::args().any(|arg| arg == "--light");
    let interaction_smoke =
        cfg!(debug_assertions) && std::env::args().any(|arg| arg == "--interaction-smoke-test");
    let startup_smoke = !interaction_smoke && std::env::args().any(|arg| arg == "--smoke-test");
    let native_smoke = std::env::args().any(|arg| arg == "--smoke-test");
    let fixture_run = a11y_fixture || interaction_smoke || native_smoke;
    let explicit_data_dir = std::env::var_os(daily::DATA_DIR_ENV)
        .is_some_and(|value| !value.to_string_lossy().trim().is_empty());
    let data_dir = if fixture_run && !explicit_data_dir {
        daily::smoke_data_dir()
    } else {
        daily::default_data_dir()
    };
    #[cfg(windows)]
    let initial_target = if a11y_fixture {
        None
    } else {
        ansa_platform_windows::capture_foreground_target(None)
    };
    if startup_smoke {
        // Progress diagnostics go to stderr so a hosted failure shows how far
        // startup got. The success marker below stays exclusive to the second
        // frame callback on stdout.
        eprintln!("Ansa native startup smoke: starting GPUI application.");
    }
    #[cfg(target_os = "macos")]
    let reopen_handle = {
        let handle = std::rc::Rc::new(std::cell::Cell::new(None));
        let for_reopen = handle.clone();
        application.on_reopen(move |cx| {
            if let Some(handle) = for_reopen.get() {
                native_host::open_from_desktop(cx, handle);
            }
        });
        handle
    };
    type StartupProfile = (
        ansa_alpha::DailyDriver,
        Option<ansa_storage::SettingSnapshot>,
        Option<ansa_storage::SettingSnapshot>,
        ansa_platform_api::hotkey::HotkeyBinding,
    );
    let profile_dir = data_dir.clone();
    let open_launcher = move |cx: &mut App, profile: Option<StartupProfile>| {
        if let Err(error) = visual::register_fonts(cx) {
            eprintln!("Could not load Geist fonts: {error}");
        }
        crate::component_theme::ensure(cx);
        // The pinned X11 backend stops its loop when the last native window
        // closes. Calling quit from inside WM_DELETE_WINDOW reborrows its
        // RefCell while the native handler still holds it.
        #[cfg(all(target_os = "linux", not(feature = "upstream-candidate")))]
        let native_close_quits = gpui::guess_compositor() == "X11";
        #[cfg(not(all(target_os = "linux", not(feature = "upstream-candidate"))))]
        let native_close_quits = false;
        if !native_close_quits {
            compat::quit_when_last_window_closes(cx).detach();
        }
        install_keybindings(cx);
        cx.bind_keys([
            KeyBinding::new("down", Next, Some("Launcher")),
            KeyBinding::new("up", Previous, Some("Launcher")),
            KeyBinding::new("pagedown", PageDown, Some("Launcher")),
            KeyBinding::new("pageup", PageUp, Some("Launcher")),
            KeyBinding::new("alt-home", First, Some("Launcher")),
            KeyBinding::new("alt-end", Last, Some("Launcher")),
            KeyBinding::new("ctrl-home", First, Some("Launcher")),
            KeyBinding::new("ctrl-end", Last, Some("Launcher")),
            KeyBinding::new("ctrl-n", Next, Some("Launcher")),
            KeyBinding::new("ctrl-p", Previous, Some("Launcher")),
            KeyBinding::new("enter", Execute, Some("Launcher")),
            KeyBinding::new("ctrl-enter", SaveCollection, Some("CollectionEditor")),
            KeyBinding::new("ctrl-o", BrowsePath, Some("ScriptPath")),
            KeyBinding::new("ctrl-backspace", RemoveTag, Some("SnippetTags")),
            KeyBinding::new("ctrl-k", Actions, Some("Launcher")),
            KeyBinding::new("ctrl-shift-h", ToggleHome, Some("Launcher")),
            KeyBinding::new("ctrl-shift-g", ToggleGlass, Some("Launcher")),
            KeyBinding::new("ctrl-shift-t", ToggleTheme, Some("Launcher")),
            KeyBinding::new("escape", Escape, Some("Launcher")),
            KeyBinding::new("ctrl-shift-c", CopyTarget, Some("Launcher")),
            KeyBinding::new("ctrl-q", Quit, Some("Launcher")),
            KeyBinding::new("tab", TabNext, Some("Launcher")),
            KeyBinding::new("shift-tab", TabPrevious, Some("Launcher")),
            KeyBinding::new("down", TabNext, Some("Setup")),
            KeyBinding::new("up", TabPrevious, Some("Setup")),
            KeyBinding::new("enter", SetupActivate, Some("Setup")),
            KeyBinding::new("space", SetupActivate, Some("Setup")),
        ]);
        let binding = profile.as_ref().map_or(
            ansa_platform_api::hotkey::HotkeyBinding::DEFAULT,
            |profile| profile.3,
        );
        let mut bounds = Bounds::centered(
            None,
            size(px(crate::home::WIDTH), px(crate::home::EXPANDED_HEIGHT)),
            cx,
        );
        if profile.as_ref().and_then(|(_, preference, _, _)| preference.as_ref()).is_some_and(|snapshot| {
            matches!(&snapshot.value, ansa_storage::SettingValue::LauncherPreferences(preference)
                if preference.window_mode == ansa_storage::WindowMode::Compact)
        }) {
            bounds.size.height = px(crate::home::Presentation::SearchOnly.height());
        }
        #[cfg(target_os = "windows")]
        {
            let gutter = px(2. * ansa_platform_windows::LAUNCHER_SHADOW_INSET);
            bounds.size.width += gutter;
            bounds.size.height += gutter;
            bounds.origin.x -= gutter / 2.;
            bounds.origin.y -= gutter / 2.;
        }
        #[cfg(target_os = "linux")]
        let appearance = InitialAppearance::for_linux(glass, linux_wayland());
        #[cfg(not(target_os = "linux"))]
        let appearance =
            InitialAppearance::new(Platform::current(), glass, macos_reduce_transparency());
        let launcher_slot: std::rc::Rc<std::cell::RefCell<Option<Entity<Launcher>>>> =
            std::rc::Rc::new(std::cell::RefCell::new(None));
        let launcher_slot_for_window = launcher_slot.clone();
        let window_task = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(320.), px(crate::home::HEADER_HEIGHT + 2.))),
                titlebar: None,
                #[cfg(target_os = "linux")]
                window_decorations: Some(gpui::WindowDecorations::Client),
                // On X11 the pinned GPUI treats PopUp as a notification window.
                // Use a regular frameless desktop window on macOS/Linux so it
                // can be selected again even if global registration fails.
                kind: if cfg!(windows) {
                    WindowKind::PopUp
                } else {
                    WindowKind::Normal
                },
                is_resizable: false,
                is_minimizable: cfg!(target_os = "linux"),
                // Windows needs its custom composition layer; macOS uses GPUI's
                // native vibrancy. Both disable GPUI's legacy accent.
                window_background: appearance.background,
                app_id: Some(LAUNCHER_APP_ID.into()),
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| {
                    let mut launcher = Launcher::new(
                        window,
                        cx,
                        a11y_fixture,
                        appearance,
                        light,
                        data_dir.clone(),
                        interaction_smoke,
                    );
                    if let Some((driver, preferences, history, _)) = profile {
                        launcher.driver = Some(driver);
                        launcher.load_launcher_preferences(preferences, history);
                        launcher.resync_search();
                    }
                    launcher
                });
                *launcher_slot_for_window.borrow_mut() = Some(view.clone());
                // On Linux the client-decorated window already owns its
                // frameless rounded panel; the component Root would add its
                // own 20px CSD shadow inset and change the anchored geometry.
                #[cfg(target_os = "linux")]
                {
                    view
                }
                #[cfg(not(target_os = "linux"))]
                {
                    cx.new(|cx| gpui_kit::component::Root::new(view, window, cx))
                }
            },
        );
        // GPUI 0.3 creates windows from a spawned task; the remaining
        // startup (frameless fixup, glass, hotkey, service timers) runs
        // once the window handle is available.
        cx.spawn(async move |cx| {
        let Ok(handle) = window_task.await else {
            *error_for_app.borrow_mut() = Some("Ansa could not create a GPUI window. Check your GPU driver and native dependencies.".to_string());
            cx.update(|cx| cx.quit());
            return;
        };
        let launcher = launcher_slot
            .borrow_mut()
            .take()
            .expect("launcher view was built with the window");
        if startup_smoke {
            eprintln!("Ansa native startup smoke: GPUI window created.");
        }
        #[cfg(target_os = "windows")]
        if let Err(error) = handle
            .update(cx, |_, window, _| {
                let hwnd =
                    native_handle(window).ok_or("Launcher HWND is unavailable".to_string())?;
                ansa_platform_windows::make_launcher_frameless(hwnd)
            })
            .map_err(|error| error.to_string())
            .and_then(|result| result)
        {
            *error_for_app.borrow_mut() = Some(error);
            cx.update(|cx| cx.quit());
            return;
        }
        #[cfg(target_os = "windows")]
        let _ = handle.update(cx, |_, window, cx| {
            launcher.update(cx, |this, cx| {
                this.place_windows_launcher();
                if this.appearance_notice.is_none() {
                    this.set_glass(glass, window);
                }
                cx.notify();
            });
        });
        if a11y_fixture {
            // Built-ins only, no discovery, account state, clipboard writes or
            // external actions. The probe starts this process and talks to it.
            let _ = handle.update(cx, |_, window, _| {
                window.on_next_frame(|window, _| {
                    use std::io::Write;
                    match native_handle(window) {
                        Some(hwnd) => {
                            println!("ANSA_UIA_READY:{hwnd}");
                            let _ = std::io::stdout().flush();
                        }
                        None => eprintln!("Ansa accessibility fixture: native HWND unavailable"),
                    }
                });
            });
        } else {
            #[cfg(windows)]
            {
                let hwnd = handle
                    .update(cx, |_, _, cx| {
                        launcher.update(cx, |this, _| {
                            this.local.invocation = this.local.invocation.wrapping_add(1);
                            this.local.insertion_target = initial_target.as_ref().map(|target| {
                                ansa_platform_windows::insertion_target_from_focus(
                                    target,
                                    this.local.invocation,
                                )
                            });
                            this.previous_target = initial_target;
                            this.native_handle
                        })
                    })
                    .ok()
                    .flatten();
                let (sender, receiver) = async_channel::bounded(1);
                let mut hotkey = ansa_platform_api::hotkey::HotkeyRegistration::suspended(
                    binding,
                    move |event| {
                        let captured = ansa_platform_windows::capture_foreground_target(hwnd);
                        let _ = sender.try_send((std::time::Instant::now(), captured, event));
                    },
                );
                let _ = handle.update(cx, |_, _, cx| {
                    launcher.update(cx, |this, cx| {
                        let chord =
                            binding.display(ansa_platform_api::host_lifecycle::HostBackend::Windows);
                        match hotkey.resume() {
                            Ok(()) => this.status.push_str(&format!(" · {chord} to summon")),
                            Err(error) => {
                                this.hotkey_notice = Some(format!("{chord} unavailable: {error}"))
                            }
                        }
                        this.hotkey = Some(hotkey);
                        cx.notify();
                    });
                });
                let hotkey_launcher = launcher.clone();
                cx.spawn(async move |cx| {
                    while let Ok((captured_at, target, event)) = receiver.recv().await {
                        // A blocked UI must not act on a stale summon intent later.
                        if captured_at.elapsed() > std::time::Duration::from_secs(1) {
                            continue;
                        }
                        if handle
                            .update(cx, |_, window, cx| {
                                hotkey_launcher.update(cx, |this, cx| {
                                    if !this.hotkey.as_ref().is_some_and(|r| r.accepts(event))
                                        || this.capture_active_shortcut(cx)
                                    {
                                        return;
                                    }
                                    this.summon_or_dismiss(target, window, cx);
                                });
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
            }
            #[cfg(not(windows))]
            if !fixture_run {
                cx.update(|cx| native_host::install_summon(cx, handle, binding));
            }

            // Windows clipboard updates also wake an immediate poll. This is
            // required for attribution: Snipping Tool can flush its offer to an
            // ownerless system object before a 700 ms poll runs.
            #[cfg(windows)]
            if !fixture_run && let Ok(watcher) = ansa_clipboard::ClipboardWatcher::start() {
                let events = watcher.receiver();
                let event_handle = handle;
                let event_launcher = launcher.clone();
                cx.spawn(async move |cx| {
                    let _watcher = watcher;
                    while events.recv().await.is_ok() {
                        if event_handle
                            .update(cx, |_, _window, cx| {
                                event_launcher.update(cx, |this, cx| {
                                    this.ensure_local_services();
                                    this.poll_clipboard(cx);
                                });
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
            }

            // Sample the foreground window so a Snipping Tool overlay can
            // attribute the ownerless image it publishes after capture.
            #[cfg(windows)]
            if !fixture_run {
                let focus_handle = handle;
                let focus_launcher = launcher.clone();
                cx.spawn(async move |cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(250))
                            .await;
                        if focus_handle
                            .update(cx, |_, _window, cx| {
                                focus_launcher.update(cx, |this, _| {
                                    this.ensure_local_services();
                                    this.note_screenshot_tool_foreground();
                                });
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
            }

            // The launcher owns history; Unix transports read and decode on
            // a worker. Fixture and smoke runs never observe the real clipboard.
            if !fixture_run {
                let poll_handle = handle;
                let poll_launcher = launcher.clone();
                cx.spawn(async move |cx| {
                    loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(700))
                            .await;
                        if poll_handle
                            .update(cx, |_, _window, cx| {
                                poll_launcher.update(cx, |this, cx| {
                                    this.ensure_local_services();
                                    this.poll_clipboard(cx);
                                });
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
            }

            // Native smoke is a window-creation check. Opening storage would
            // leave nothing usable behind and can migrate a developer's real
            // profile, so it only runs when ANSA_DATA_DIR is explicit.
            if !interaction_smoke && (!native_smoke || explicit_data_dir) {
                // `--setup` comes from the installer's run entry; a profile that
                // has never started setup gets the same card, so a launch from
                // Start or Explorer still lands on first-run setup.
                let requested = std::env::args().any(|arg| arg == "--setup");
                if !fixture_run {
                    let _ = handle.update(cx, |_, window, cx| {
                        launcher.update(cx, |this, cx| {
                            let Some(driver) = this.driver.as_ref() else {
                                return;
                            };
                            let status = driver.onboarding().status();
                            let first_run = status == ansa_onboarding::OnboardingStatus::NotStarted;
                            if !status.is_completed() && (requested || first_run) {
                                this.open_setup(window, cx);
                            }
                        });
                    });
                }
                let _ = handle.update(cx, |_, _, cx| {
                    launcher.update(cx, |this, cx| this.refresh_catalog(cx))
                });
            }
        }
        #[cfg(target_os = "macos")]
        reopen_handle.set(Some(handle));
        #[cfg(not(windows))]
        let _ = handle.update(cx, |_, window, _| window.set_window_title("Ansa"));
        #[cfg(windows)]
        cx.update(|cx| cx.activate(true));
        #[cfg(target_os = "macos")]
        if fixture_run {
            cx.update(|cx| cx.activate(true));
        }
        #[cfg(not(windows))]
        if !fixture_run {
            cx.update(|cx| native_host::open_from_desktop(cx, handle));
        }
        #[cfg(debug_assertions)]
        if interaction_smoke {
            let _ = handle.update(cx, |_, window, _| smoke::start(launcher.clone(), window));
        }
        if startup_smoke {
            let _ = handle.update(cx, |_, window, _| {
                window.on_next_frame(|window, _| {
                    eprintln!("Ansa native startup smoke: first frame callback reached.");
                    window.on_next_frame(|_, cx| {
                        println!(
                            "Ansa native startup smoke: window opened and two GPUI frame callbacks reached, exiting with success."
                        );
                        cx.quit();
                    });
                });
            });
        }
        // GPUI's synchronous X11 MapWindow check can leave mapping events
        // queued without waking calloop. Activation wakes delivery; fixtures
        // otherwise skip normal summon setup.
        #[cfg(target_os = "linux")]
        if (startup_smoke || interaction_smoke) && gpui::guess_compositor() == "X11" {
            let _ = handle.update(cx, |_, window, _| window.activate_window());
        }
        }).detach();
    };
    application.with_assets(visual::Icons).run(move |cx| {
        if fixture_run {
            open_launcher(cx, None);
            return;
        }
        cx.spawn(async move |cx| {
            // Read the initial preference before exposing a window, without
            // doing storage open/migration on the platform event loop.
            let profile = cx
                .background_executor()
                .spawn(async move {
                    let driver = ansa_alpha::DailyDriver::open(&profile_dir).ok()?;
                    let preferences = driver
                        .get_setting(ansa_storage::SettingKey::LauncherPreferences)
                        .ok()
                        .flatten();
                    let history = driver
                        .get_setting(ansa_storage::SettingKey::LauncherHistory)
                        .ok()
                        .flatten();
                    let binding = crate::summon::saved(&driver);
                    Some((driver, preferences, history, binding))
                })
                .await;
            cx.update(|cx| open_launcher(cx, profile));
        })
        .detach();
    });
    let error = startup_error.borrow_mut().take();
    error.map_or(Ok(()), Err)
}

#[cfg(target_os = "windows")]
fn native_handle(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
        _ => None,
    }
}

#[cfg(not(target_os = "windows"))]
fn native_handle(_window: &Window) -> Option<isize> {
    // This is a Windows HWND adapter, not a cross-platform handle probe:
    // non-Windows handles are never Win32 HWNDs, so return None without
    // probing. (GPUI 0.3.0's X11 HasWindowHandle returns an Xcb handle or
    // HandleError::Unavailable instead of panicking as in 0.2.2, but the
    // result still could not be a Win32 handle on this target.)
    None
}

#[cfg(test)]
mod platform_appearance_tests {
    use super::*;

    #[test]
    pub(crate) fn linux_x11_keeps_an_opaque_fallback() {
        for requested in [false, true] {
            let appearance = InitialAppearance::for_linux(requested, false);
            assert_eq!(appearance.background, WindowBackgroundAppearance::Opaque);
            assert_eq!(
                glass_label(
                    Platform::Linux,
                    appearance.background == WindowBackgroundAppearance::Blurred,
                    appearance.unavailable.is_some(),
                ),
                "Glass: Unavailable"
            );
        }
    }

    #[test]
    pub(crate) fn linux_wayland_requests_compositor_blur_and_can_turn_it_off() {
        let on = InitialAppearance::for_linux(true, true);
        assert_eq!(on.background, WindowBackgroundAppearance::Blurred);
        assert!(on.requested);
        assert_eq!(on.unavailable, None);
        assert_eq!(
            glass_label(Platform::Linux, true, false),
            "Glass: Requested"
        );

        let off = InitialAppearance::for_linux(false, true);
        assert_eq!(off.background, WindowBackgroundAppearance::Transparent);
        assert!(!off.requested);
        assert_eq!(off.unavailable, None);
        assert_eq!(glass_label(Platform::Linux, false, false), "Glass: Off");
    }

    #[test]
    pub(crate) fn macos_reports_requested_vibrancy_and_honors_reduce_transparency() {
        let requested = InitialAppearance::new(Platform::MacOs, true, false);
        assert_eq!(requested.background, WindowBackgroundAppearance::Blurred);
        assert_eq!(requested.unavailable, None);
        assert_eq!(
            glass_label(
                Platform::MacOs,
                requested.background == WindowBackgroundAppearance::Blurred,
                requested.unavailable.is_some(),
            ),
            "Glass: Requested"
        );
        let fallback = InitialAppearance::new(Platform::MacOs, true, true);
        assert_eq!(fallback.background, WindowBackgroundAppearance::Opaque);
        assert!(fallback.unavailable.is_some());
        assert_eq!(
            glass_label(
                Platform::MacOs,
                fallback.background == WindowBackgroundAppearance::Blurred,
                fallback.unavailable.is_some(),
            ),
            "Glass: Unavailable"
        );
        let disabled = InitialAppearance::new(Platform::MacOs, false, false);
        assert_ne!(disabled.background, WindowBackgroundAppearance::Blurred);
        assert_eq!(glass_label(Platform::MacOs, false, false), "Glass: Off");
        // A user who chose Off is not Unavailable, even while the OS Reduce
        // Transparency setting is enabled.
        let disabled = InitialAppearance::new(Platform::MacOs, false, true);
        assert_eq!(disabled.background, WindowBackgroundAppearance::Transparent);
        assert!(disabled.unavailable.is_none());
        assert_eq!(glass_label(Platform::MacOs, false, false), "Glass: Off");
    }

    #[test]
    pub(crate) fn macos_reduce_transparency_re_evaluation_preserves_the_requested_glass() {
        // Requested -> OS forces an opaque fallback -> OS setting cleared.
        // The saved request, not the effective background, drives the restore.
        let request = MacGlassRequest::new(true);
        let unavailable = request.evaluate(true);
        assert_eq!(unavailable.background, WindowBackgroundAppearance::Opaque);
        assert!(unavailable.requested);
        assert!(unavailable.unavailable.is_some());
        assert_eq!(
            glass_label(Platform::MacOs, false, true),
            "Glass: Unavailable"
        );

        let restored = request.evaluate(false);
        assert_eq!(restored.background, WindowBackgroundAppearance::Blurred);
        assert!(restored.requested);
        assert!(restored.unavailable.is_none());
        assert_eq!(
            glass_label(Platform::MacOs, true, false),
            "Glass: Requested"
        );

        // The same re-evaluation after an explicit Off must stay off.
        let off = request.toggled();
        assert_eq!(
            off.evaluate(true).background,
            WindowBackgroundAppearance::Transparent
        );
        assert!(off.evaluate(true).unavailable.is_none());
        let still_off = off.evaluate(false);
        assert_eq!(
            still_off.background,
            WindowBackgroundAppearance::Transparent
        );
        assert!(still_off.unavailable.is_none());
        assert_eq!(glass_label(Platform::MacOs, false, false), "Glass: Off");
    }

    #[test]
    pub(crate) fn unsupported_platforms_are_explicitly_opaque() {
        let appearance = InitialAppearance::new(Platform::Other, true, false);
        assert_eq!(appearance.background, WindowBackgroundAppearance::Opaque);
        assert!(appearance.unavailable.is_some());
        assert_eq!(
            glass_label(Platform::Other, false, appearance.unavailable.is_some()),
            "Glass: Unavailable"
        );
    }

    #[test]
    pub(crate) fn windows_starts_transparent_so_the_rounded_panel_has_no_backdrop() {
        let startup = InitialAppearance::new(Platform::Windows, true, false);
        assert_eq!(startup.background, WindowBackgroundAppearance::Transparent);
        assert!(startup.unavailable.is_none());
    }
}
