//! Modernized ansa window composition.
//!
//! Mirrors the reference layout: a focused search/breadcrumb header, scope bar,
//! 5:6 split list and live preview with numbered action tiles, and a compact
//! footer. Every surface keeps ansa's existing state, handlers and shortcuts.

use crate::design::{
    self, Tokens, action_area, action_button, empty_message, group_label, preview_column,
    split_layout, tile_box,
};
use crate::feature_mode::{FeatureForm, FeatureKind, FeatureMode};
use crate::home::Presentation;
use crate::surface_actions::{clipboard_actions, script_actions, snippet_actions};
use crate::visual::{Icon, Palette, icon, logo_mark};
use crate::*;
use gpui::{AnyElement, Context, Div, FontWeight, SharedString, Window, div, px, uniform_list};
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::list::ListItem;
use gpui_kit::component::{FocusableExt as _, Sizable as _};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QuickScope {
    Everything,
    Clipboard,
    Calculator,
    Snippets,
    Scripts,
    Windows,
}

impl QuickScope {
    fn query_value(self) -> &'static str {
        match self {
            Self::Everything => "",
            Self::Clipboard => "clipboard ",
            Self::Calculator => "= ",
            Self::Snippets => "snippets ",
            Self::Scripts => "scripts ",
            Self::Windows => "window management ",
        }
    }
}

const QUICK_SCOPES: [(QuickScope, &str, &str, &str); 5] = [
    (QuickScope::Clipboard, "Clipboard", "clipboard", "Alt 1"),
    (QuickScope::Calculator, "Calculator", "calculator", "Alt 2"),
    (QuickScope::Snippets, "Snippets", "snippets", "Alt 3"),
    (QuickScope::Scripts, "Scripts", "scripts", "Alt 4"),
    (QuickScope::Windows, "Windows", "windows", "Alt 5"),
];

impl Launcher {
    pub(crate) fn quick_scope(&self) -> Option<QuickScope> {
        if let Some(mode) = self.local.mode.as_ref() {
            return Some(match mode.kind() {
                FeatureKind::Clipboard => QuickScope::Clipboard,
                FeatureKind::Snippets => QuickScope::Snippets,
                FeatureKind::Scripts => QuickScope::Scripts,
                FeatureKind::Windows => QuickScope::Windows,
            });
        }
        query_route_is_calculator(self.engine.query()).then_some(QuickScope::Calculator)
    }

    pub(crate) fn switch_scope(
        &mut self,
        scope: QuickScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing(cx) || self.form_open() || self.setup.is_some() {
            return;
        }
        self.panel = None;
        self.detail = None;
        self.local.clipboard_menu = None;
        self.local.clipboard_type_open = false;
        self.local.snippet_menu = None;
        self.local.script_menu = None;
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        {
            self.local.window_menu = None;
        }
        if self.home.alias_target.is_some() {
            self.cancel_alias_editor(window, cx);
        }
        self.set_window_query(scope.query_value(), window, cx);
        if self.local.mode.is_some() {
            self.focus_feature_search(window, cx);
        } else {
            compat::focus(window, &self.input.focus_handle(cx), cx);
        }
        cx.notify();
    }

    pub(crate) fn open_settings_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_composing(cx) || self.form_open() || self.setup.is_some() {
            return;
        }
        if self.settings_window_open {
            if let Some(handle) = self.settings_window {
                let _ = handle.update(cx, |_, window, _| window.activate_window());
            }
            return;
        }
        self.panel = None;
        self.local.clipboard_menu = None;
        self.local.clipboard_type_open = false;
        self.local.snippet_menu = None;
        self.local.script_menu = None;
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        {
            self.local.window_menu = None;
        }
        if self.home.alias_target.is_some() {
            self.cancel_alias_editor(window, cx);
        }
        self.settings_window_open = true;
        // The launcher is a topmost popup window; hide it while the ordinary
        // taskbar Settings window is open so it cannot cover Settings or steal
        // its mouse input. It is restored when Settings closes.
        #[cfg(windows)]
        if let Some(handle) = self.native_handle {
            // Settings is an ordinary window, so drop the launcher's topmost
            // flag while it is hidden. This keeps a taskbar settings window from
            // opening underneath the always-on-top launcher on any DWM timing.
            let _ = ansa_platform_windows::set_launcher_topmost(handle, false);
            let _ = ansa_platform_windows::set_launcher_visible(handle, false);
            self.visible = false;
        }
        let weak = cx.entity().downgrade();
        let weak_for_view = weak.clone();
        let weak_for_spawn = weak;
        let glass = self.glass;
        let bounds = Bounds::centered(
            None,
            size(
                px(crate::settings_surface::SETTINGS_WINDOW_WIDTH),
                px(crate::settings_surface::SETTINGS_WINDOW_HEIGHT),
            ),
            cx,
        );
        let icon = crate::visual::window_icon(self.light);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(
                px(crate::settings_surface::SETTINGS_MIN_WIDTH),
                px(crate::settings_surface::SETTINGS_MIN_HEIGHT),
            )),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some("ansa settings".into()),
                appears_transparent: true,
                traffic_light_position: None,
            }),
            kind: WindowKind::Normal,
            focus: true,
            show: true,
            is_resizable: true,
            is_minimizable: true,
            window_background: if glass {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            },
            app_id: Some(crate::shell::LAUNCHER_APP_ID.into()),
            icon,
            ..Default::default()
        };
        let task = cx.open_window(options, move |window, cx| {
            cx.new(|cx| crate::settings_surface::SettingsWindow::new(weak_for_view, window, cx))
        });
        cx.spawn(async move |_, cx| match task.await {
            Ok(handle) => {
                let window_id = handle.window_id();
                let _ = handle.update(cx, |_, window, _| window.activate_window());
                let weak_closed = weak_for_spawn.clone();
                let _ = weak_for_spawn.update(cx, |this, cx| {
                    if !this.settings_window_open {
                        let _ = handle.update(cx, |_, window, _| window.remove_window());
                        return;
                    }
                    this.settings_window = Some(handle);
                    let sub = cx.on_window_closed(move |cx, closed| {
                        if closed != window_id {
                            return;
                        }
                        if let Some(launcher) = weak_closed.upgrade() {
                            let main = launcher.read(cx).main_window;
                            if let Some(main) = main {
                                #[cfg(target_os = "windows")]
                                let _ = main.update(cx, |_, window, cx| {
                                    let _ = weak_closed.update(cx, |this, cx| {
                                        this.on_settings_closed(window, cx);
                                    });
                                });
                                #[cfg(not(target_os = "windows"))]
                                if let Some(main) = main.downcast::<Launcher>() {
                                    let _ = main.update(cx, |this, window, cx| {
                                        this.on_settings_closed(window, cx);
                                    });
                                    // X11/AppKit can still be settling the
                                    // closed window's focus transition; assert
                                    // the launcher again on the next turn.
                                    cx.spawn(async move |cx| {
                                        cx.background_executor()
                                            .timer(std::time::Duration::from_millis(80))
                                            .await;
                                        let _ = main.update(cx, |_, window, _| {
                                            window.activate_window();
                                        });
                                    })
                                    .detach();
                                }
                            } else {
                                let _ = weak_closed.update(cx, |this, cx| {
                                    this.settings_window = None;
                                    this.settings_window_open = false;
                                    cx.notify();
                                });
                            }
                        }
                    });
                    this._settings_closed = Some(sub);
                    cx.notify();
                });
            }
            Err(error) => {
                eprintln!("ansa settings window: {error}");
                let _ = weak_for_spawn.update(cx, |this, cx| {
                    this.settings_window_open = false;
                    #[cfg(windows)]
                    if let Some(handle) = this.native_handle {
                        let _ = ansa_platform_windows::set_launcher_visible(handle, true);
                        if !(this.demo && this.demo_taskbar_window) {
                            let _ = ansa_platform_windows::set_launcher_topmost(handle, true);
                        }
                        this.visible = true;
                    }
                    this.status = format!("Could not open settings: {error}");
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn on_settings_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_window = None;
        self.settings_window_open = false;
        if self.appearance_dirty {
            self.appearance_dirty = false;
            self.apply_appearance_to_window(window, cx);
        }
        #[cfg(windows)]
        if let Some(handle) = self.native_handle {
            self.place_windows_launcher();
            let _ = ansa_platform_windows::set_launcher_visible(handle, true);
            if !(self.demo && self.demo_taskbar_window) {
                let _ = ansa_platform_windows::set_launcher_topmost(handle, true);
            }
            self.visible = true;
        }
        window.activate_window();
        if self.setup.is_some() {
            compat::focus(window, &self.setup_focus, cx);
        } else {
            self.restore_launcher_focus(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn run_action_slot(
        &mut self,
        slot: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing(cx) || self.form_open() {
            return;
        }
        if let Some(kind) = self.local.mode.as_ref().map(FeatureMode::kind) {
            match kind {
                FeatureKind::Clipboard => {
                    if let Some(item) = clipboard_actions(self).get(slot).cloned() {
                        self.run_clipboard_action(item.action, window, cx);
                    }
                }
                FeatureKind::Snippets => {
                    if let Some(item) = snippet_actions(self).get(slot).cloned() {
                        self.run_snippet_action(item.action, window, cx);
                    }
                }
                FeatureKind::Scripts => {
                    if let Some(item) = script_actions(self).get(slot).cloned() {
                        self.run_script_action(item.action, window, cx);
                    }
                }
                FeatureKind::Windows => match slot {
                    0 => self.execute_primary(window, cx),
                    1 => {
                        self.toggle_feature_menu(window, cx);
                        cx.notify();
                    }
                    _ => {}
                },
            }
            return;
        }
        if query_route_is_calculator(self.engine.query()) {
            match slot {
                0 => self.execute_primary(window, cx),
                1 => self.copy_target(window, cx),
                _ => {}
            }
            return;
        }
        if self.emoji_query.is_some() {
            if slot == 0 {
                self.execute_primary(window, cx);
            }
            return;
        }
        if self.panel.is_some() {
            return;
        }
        let Some(command) = self.engine.selected().cloned() else {
            return;
        };
        match slot {
            0 => self.execute_primary(window, cx),
            1 => self.copy_target(window, cx),
            2 => {
                if self.can_favorite(&command) {
                    self.change_favorite(&command.id, 0, cx);
                    cx.notify();
                } else {
                    self.toggle_actions(window, cx);
                }
            }
            3 if self.can_favorite(&command) => self.toggle_actions(window, cx),
            _ => {}
        }
    }

    pub(crate) fn render_modern(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let presentation = self.presentation();
        let expanded = presentation == Presentation::Expanded;
        let palette = Palette::for_window(self.light, self.glass);
        let tokens = Tokens::new(palette);
        let theme = palette.theme;
        let route = route_query(self.engine.query());
        let is_calculator = matches!(route, QueryRoute::Calculator(_));
        let calculation = match &route {
            QueryRoute::Calculator(Ok(value)) => Some(value.format()),
            _ => None,
        };
        let calculation_unit = match &route {
            QueryRoute::Calculator(Ok(value)) => value.unit().map(|unit| unit.symbol()),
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
        let kind = feature.map(FeatureMode::kind);
        let is_clipboard = kind == Some(FeatureKind::Clipboard);
        let is_snippets = kind == Some(FeatureKind::Snippets);
        let is_scripts = kind == Some(FeatureKind::Scripts);
        let is_windows = kind == Some(FeatureKind::Windows);
        let collection_form = self
            .local
            .form
            .as_ref()
            .filter(|_| is_snippets || is_scripts);
        let form_open = collection_form.is_some();
        #[cfg(windows)]
        let window_editor_open = self.local.window_config.editor.is_some();
        #[cfg(not(windows))]
        let window_editor_open = false;

        let root_context = if matches!(feature, Some(FeatureMode::Windows(_))) {
            self.local
                .mode
                .as_ref()
                .map(FeatureMode::status)
                .unwrap_or_default()
        } else if feature.is_none()
            && !is_emoji
            && !is_calculator
            && self.detail.is_none()
            && self.setup.is_none()
        {
            if self.engine.query().is_empty() {
                "Home".to_owned()
            } else {
                "Search".to_owned()
            }
        } else {
            self.status.clone()
        };
        #[cfg(windows)]
        let hotkey_notice = self.hotkey_notice.as_deref();
        #[cfg(not(windows))]
        let native_notice = self.native_host.hotkey_notice();
        #[cfg(not(windows))]
        let hotkey_notice = native_notice.as_deref();
        let status_text = self.selection_announcement_or(
            match hotkey_notice.filter(|_| self.engine.query().is_empty()) {
                Some(notice) => format!("{notice} · {root_context}"),
                None => root_context,
            },
        );
        let status_text = match &self.appearance_notice {
            Some(notice) => format!("Appearance unavailable: {notice} · {status_text}"),
            None => status_text,
        };
        let status_text = if self.demo && !status_text.contains("Demo mode") {
            format!("{status_text} · Demo mode")
        } else {
            status_text
        };

        // The panel is the single rounded silhouette for the launcher. Any
        // full-width footer tint is part of this quad instead of a separate
        // child background, so child antialiasing cannot thicken or shift the
        // visible perimeter.
        let footer_height = if form_open {
            Some(design::FORM_FOOTER_HEIGHT)
        } else if expanded {
            Some(design::FOOTER_HEIGHT)
        } else {
            None
        };
        let panel_background = if self.setup.is_some() {
            gpui::solid_background(gpui::rgb(crate::setup_surface::canvas_color(self.light)))
        } else if let Some(footer_height) = footer_height {
            let panel_height = self.launcher_height();
            let base = if self.glass {
                theme.glass_tint()
            } else {
                theme.background
            };
            let tint = tokens.bg.opacity(0.35);
            let footer_alpha = tint.a + base.a * (1. - tint.a);
            let footer_color = theme.background.opacity(footer_alpha);
            let split = ((panel_height - footer_height) / panel_height).clamp(0., 1.);
            gpui::linear_gradient(
                180.,
                gpui::linear_color_stop(base, split),
                gpui::linear_color_stop(footer_color, split),
            )
        } else {
            theme.window_background(self.glass)
        };

        let corner_radius = if self.launcher_shadow_enabled() {
            visual::CORNER_RADIUS
        } else {
            visual::CAPTURE_CORNER_RADIUS
        };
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
            .rounded(px(corner_radius))
            .bg(panel_background)
            .text_color(tokens.ink)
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
            .on_action(cx.listener(|this, _: &SaveCollection, window, cx| {
                if this.local.clipboard_edit.is_some() {
                    this.save_clipboard_editor(window, cx);
                } else {
                    this.save_form(window, cx);
                }
            }))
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
            .on_action(cx.listener(|this, _: &QuickEverything, window, cx| {
                this.switch_scope(QuickScope::Everything, window, cx)
            }))
            .on_action(cx.listener(|this, _: &QuickClipboard, window, cx| {
                this.switch_scope(QuickScope::Clipboard, window, cx)
            }))
            .on_action(cx.listener(|this, _: &QuickCalculator, window, cx| {
                this.switch_scope(QuickScope::Calculator, window, cx)
            }))
            .on_action(cx.listener(|this, _: &QuickSnippets, window, cx| {
                this.switch_scope(QuickScope::Snippets, window, cx)
            }))
            .on_action(cx.listener(|this, _: &QuickScripts, window, cx| {
                this.switch_scope(QuickScope::Scripts, window, cx)
            }))
            .on_action(cx.listener(|this, _: &QuickWindows, window, cx| {
                this.switch_scope(QuickScope::Windows, window, cx)
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open_settings_screen(window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &ActSlot1, window, cx| this.run_action_slot(0, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ActSlot2, window, cx| this.run_action_slot(1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ActSlot3, window, cx| this.run_action_slot(2, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ActSlot4, window, cx| this.run_action_slot(3, window, cx)),
            )
            .on_action(cx.listener(|this, _: &PinSlot1, window, cx| {
                this.activate_pinned_shortcut(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot2, window, cx| {
                this.activate_pinned_shortcut(2, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot3, window, cx| {
                this.activate_pinned_shortcut(3, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot4, window, cx| {
                this.activate_pinned_shortcut(4, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot5, window, cx| {
                this.activate_pinned_shortcut(5, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot6, window, cx| {
                this.activate_pinned_shortcut(6, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot7, window, cx| {
                this.activate_pinned_shortcut(7, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot8, window, cx| {
                this.activate_pinned_shortcut(8, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PinSlot9, window, cx| {
                this.activate_pinned_shortcut(9, window, cx);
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
        } else if form_open {
            let form = collection_form.expect("checked");
            panel.child(self.render_form_window(form, palette, tokens, window, cx))
        } else if expanded {
            panel.child(self.render_expanded(
                palette,
                tokens,
                window,
                cx,
                is_clipboard,
                is_snippets,
                is_scripts,
                is_windows,
                is_calculator,
                calculation,
                calculation_unit,
                calculation_error,
                is_emoji,
                emoji_count,
                count,
                window_editor_open,
                &status_text,
            ))
        } else if presentation == Presentation::FavoritesStrip {
            panel
                .child(self.render_header(palette, tokens, presentation, window, cx))
                .child(self.compact_favorites(palette, window, cx))
        } else {
            panel.child(self.render_header(palette, tokens, presentation, window, cx))
        };

        #[cfg(target_os = "windows")]
        let panel = panel.on_mouse_down_out(cx.listener(|this, _, window, cx| {
            if this.visible && !this.demo {
                this.dismiss(true, window, cx);
            }
        }));
        crate::visual::with_launcher_shadow(panel, self.launcher_shadow_enabled())
            .into_any_element()
    }

    fn selection_announcement_or(&self, fallback: String) -> String {
        #[cfg(feature = "upstream-candidate")]
        {
            self.selection_announcement.clone().unwrap_or(fallback)
        }
        #[cfg(not(feature = "upstream-candidate"))]
        {
            fallback
        }
    }

    fn render_header(
        &self,
        palette: Palette,
        tokens: Tokens,
        presentation: Presentation,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let search_input = self.feature_search_input().clone();
        let is_clipboard = matches!(
            self.local.mode.as_ref().map(FeatureMode::kind),
            Some(FeatureKind::Clipboard)
        );
        let expanded = presentation == Presentation::Expanded;
        let back = self.detail.is_some() || self.panel.is_some();
        let search_back = crate::launcher_view::icon_control(
            "search-back",
            Icon::Back,
            tokens.muted,
            palette,
            cx,
        )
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
            } else if this.panel.is_some() {
                this.close_actions(window, cx);
            } else if this.detail.is_some() {
                this.detail = None;
                this.focus_feature_search(window, cx);
                cx.notify();
            } else if this.local.mode.is_some() {
                this.switch_scope(QuickScope::Everything, window, cx);
            } else if matches!(route_query(this.engine.query()), QueryRoute::Calculator(_))
                || this.emoji_query.is_some()
            {
                if !this.is_composing(cx) {
                    this.input.update(cx, |input, cx| input.clear(window, cx));
                    compat::focus(window, &this.input.focus_handle(cx), cx);
                }
            } else {
                window.dispatch_action(Box::new(Escape), cx);
            }
        }));
        let logo = div()
            .id("launcher-home-mark")
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(|style| style.bg(tokens.raised))
            .on_click(cx.listener(|this, _, window, cx| {
                this.switch_scope(QuickScope::Everything, window, cx);
            }))
            .child(logo_mark(24., tokens.accent));
        let settings_button = crate::launcher_view::icon_control(
            "header-settings",
            Icon::Settings,
            tokens.faint,
            palette,
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.open_settings_screen(window, cx);
        }));
        let settings_button =
            crate::launcher_view::with_tooltip(settings_button, "Settings · Ctrl ,");

        let mut header = div()
            .h(px(design::HEADER_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(16.))
            .when(presentation != Presentation::SearchOnly, |el| {
                el.border_b_1().border_color(tokens.line)
            });
        if back {
            header = header.child(search_back);
        } else {
            header = header.child(logo);
        }
        header = header.child(div().flex_1().min_w_0().child(search_input));
        if !back && is_clipboard {
            header = header.child(clipboard_surface::header_dropdown(self, palette, cx));
        }
        if !back && self.engine.query().is_empty() {
            header = header.child(self.presentation_control(expanded, palette, cx));
        }
        header = header.child(settings_button);
        header
    }

    pub(crate) fn quick_scope_visible(&self, scope: QuickScope) -> bool {
        let prefs = &self.home.preferences;
        prefs.quick_bar
            && match scope {
                QuickScope::Everything => true,
                QuickScope::Clipboard => prefs.quick_bar_clipboard,
                QuickScope::Calculator => prefs.quick_bar_calculator,
                QuickScope::Snippets => prefs.quick_bar_snippets,
                QuickScope::Scripts => prefs.quick_bar_scripts,
                QuickScope::Windows => prefs.quick_bar_windows,
            }
    }

    fn render_quick_bar(&self, palette: Palette, tokens: Tokens, cx: &mut Context<Self>) -> Div {
        let active = self.quick_scope();
        let _ = palette;
        div()
            .h(px(design::QUICKBAR_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(4.))
            .px(px(12.))
            .border_b_1()
            .border_color(tokens.line)
            .children(
                QUICK_SCOPES
                    .iter()
                    .filter(|(scope, ..)| self.quick_scope_visible(*scope))
                    .map(|(scope, label, slug, key)| {
                        let selected = active == Some(*scope);
                        let scope = *scope;
                        let bg = if selected {
                            tokens.raised
                        } else {
                            tokens.bg.opacity(0.0)
                        };
                        let fg = if selected { tokens.ink } else { tokens.faint };
                        let hover_bg = if selected {
                            tokens.raised
                        } else {
                            tokens.bg.opacity(0.0)
                        };
                        let hover_fg = if selected { tokens.ink } else { tokens.muted };
                        let variant = ButtonCustomVariant::new(cx)
                            .color(bg)
                            .foreground(fg)
                            .hover(hover_bg)
                            .hover_foreground(hover_fg)
                            .active(tokens.raised)
                            .shadow(false);
                        Button::new(SharedString::from(format!("quick-scope:{slug}")))
                            .custom(variant)
                            .h(px(26.))
                            .px(px(10.))
                            .rounded(px(10.))
                            .flex_none()
                            .bg(bg)
                            .text_color(fg)
                            .cursor_pointer()
                            .focus_ring(false)
                            .tab_stop(false)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.switch_scope(scope, window, cx);
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .line_height(px(18.))
                                            .whitespace_nowrap()
                                            .child(*label),
                                    )
                                    .child(
                                        div()
                                            .font_family(visual::MONO)
                                            .text_size(px(10.5))
                                            .line_height(px(14.))
                                            .text_color(if selected {
                                                tokens.muted
                                            } else {
                                                tokens.faint.opacity(0.7)
                                            })
                                            .child(*key),
                                    ),
                            )
                    }),
            )
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .font_family(visual::MONO)
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .text_color(tokens.faint)
                    .child("Alt 1–5 scope"),
            )
    }

    fn render_footer(
        &self,
        tokens: Tokens,
        status_text: String,
        actions_focused: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let live = status_text.clone();
        let receipt = live.to_lowercase();
        let is_receipt = [
            "copied",
            "saved",
            "inserted",
            "updated",
            "pasted",
            "opened",
            "pinned",
            "unpinned",
            "deleted",
            "cleared",
            "moved",
            "applied",
            "ran ",
            "created",
            "duplicated",
        ]
        .iter()
        .any(|word| receipt.contains(word));
        let status_content = div()
            .text_color(tokens.muted)
            .truncate()
            .flex_1()
            .font_family(visual::MONO)
            .text_size(px(11.5))
            .line_height(px(16.))
            .child(status_text);
        #[cfg(feature = "upstream-candidate")]
        let status_node = crate::live_status::LiveStatus::new(live, status_content);
        #[cfg(not(feature = "upstream-candidate"))]
        let status_node = status_content;
        let is_clipboard = matches!(
            self.local.mode.as_ref(),
            Some(crate::feature_mode::FeatureMode::Clipboard(_))
        );
        div()
            .track_focus(&self.actions_focus)
            .h(px(design::FOOTER_HEIGHT))
            .flex_none()
            .px(px(16.))
            .border_t_1()
            .border_color(if actions_focused {
                tokens.accent
            } else {
                tokens.line
            })
            .flex()
            .items_center()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(is_receipt, |el| {
                        el.child(icon(Icon::CheckList, 14., tokens.accent))
                    })
                    .child(status_node),
            )
            .when(is_clipboard, |el| {
                el.child(
                    div()
                        .flex_none()
                        .font_family(visual::MONO)
                        .text_size(px(11.))
                        .text_color(tokens.muted)
                        .child(ansa_platform_api::foreground::destination_label(
                            self.local.foreground_app.as_ref(),
                        )),
                )
            })
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .font_family(visual::MONO)
                    .text_size(px(11.5))
                    .line_height(px(16.))
                    .text_color(tokens.faint)
                    .child("↑↓ move")
                    .child("Ctrl , settings")
                    .child(crate::design::footer_actions_button(tokens, cx)),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_expanded(
        &mut self,
        palette: Palette,
        tokens: Tokens,
        window: &mut Window,
        cx: &mut Context<Self>,
        is_clipboard: bool,
        is_snippets: bool,
        is_scripts: bool,
        is_windows: bool,
        is_calculator: bool,
        calculation: Option<String>,
        calculation_unit: Option<&'static str>,
        calculation_error: Option<String>,
        is_emoji: bool,
        emoji_count: usize,
        count: usize,
        window_editor_open: bool,
        status_text: &str,
    ) -> Div {
        let presentation = Presentation::Expanded;
        let show_quick_bar = self.detail.is_none()
            && self.setup.is_none()
            && !window_editor_open
            && !is_emoji
            && self.home.preferences.quick_bar
            && QUICK_SCOPES
                .iter()
                .any(|(scope, ..)| self.quick_scope_visible(*scope));
        let catalog_warning =
            if !is_snippets && !is_scripts && !self.engine.query().trim().is_empty() {
                if !self.catalog_skipped.is_empty() || self.catalog_warning.is_some() {
                    let text = match (
                        self.catalog_warning.as_deref(),
                        daily::skipped_warning(&self.catalog_skipped),
                    ) {
                        (Some(warning), Some(skipped)) => format!("{warning} · {skipped}"),
                        (Some(warning), None) => warning.to_owned(),
                        (None, Some(skipped)) => skipped,
                        (None, None) => String::new(),
                    };
                    Some(text)
                } else {
                    None
                }
            } else {
                None
            };

        let body: AnyElement = if let Some(detail) = self.detail.clone() {
            let heading = detail
                .lines()
                .next()
                .unwrap_or("Command details")
                .to_owned();
            div()
                .id("details")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scroll()
                .px(px(24.))
                .py(px(16.))
                .line_height(px(24.))
                .child(
                    div()
                        .font_family(visual::SERIF)
                        .text_size(px(22.))
                        .text_color(tokens.ink)
                        .child(heading),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .text_size(px(13.))
                        .line_height(px(21.))
                        .text_color(tokens.muted)
                        .child(detail.lines().skip(1).collect::<Vec<_>>().join("\n")),
                )
                .into_any_element()
        } else if is_clipboard {
            clipboard_surface::body(self, palette, window, cx).into_any_element()
        } else if is_snippets {
            snippet_surface::body(self, palette, cx).into_any_element()
        } else if is_scripts {
            script_surface::body(self, palette, cx).into_any_element()
        } else if is_windows {
            #[cfg(windows)]
            if window_editor_open {
                return self.render_window_editor_shell(palette, tokens, window, cx, status_text);
            }
            let windows_surface = if let Some(FeatureMode::Windows(mode)) = self.local.mode.as_ref()
            {
                crate::window_surface::body(self, mode, palette, window, cx)
            } else {
                div()
            };
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .child(windows_surface)
                .into_any_element()
        } else if is_calculator {
            self.calculator_surface(
                palette,
                tokens,
                calculation,
                calculation_unit,
                calculation_error,
                cx,
            )
            .into_any_element()
        } else if is_emoji {
            self.emoji_surface(palette, tokens, emoji_count, cx)
                .into_any_element()
        } else {
            let left: AnyElement = if count > 0 {
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(self.render_results(palette, cx))
                    .into_any_element()
            } else if !self.engine.query().trim().is_empty() {
                empty_message(
                    format!("Nothing for “{}”", self.engine.query()),
                    "Try a different search, or type = to calculate.",
                    tokens,
                )
                .into_any_element()
            } else {
                empty_message(
                    "Nothing here yet",
                    "Search apps, files and commands, or open a scope above.",
                    tokens,
                )
                .into_any_element()
            };
            let right_preview = self.root_preview(palette, tokens, window, cx);
            let actions = self.root_action_grid(palette, tokens, cx);
            let right = preview_column(right_preview, actions);
            let split = split_layout(left, right, tokens.line).relative();

            let mut content = div()
                .relative()
                .flex_1()
                .min_h_0()
                .w_full()
                .flex()
                .flex_col()
                .child(split)
                .when_some(self.panel.as_ref(), |el, panel| {
                    el.child(self.actions_panel(panel, palette, window, cx))
                });
            if self.home.alias_target.is_some() {
                content = content.child(self.alias_editor(palette));
            }
            content.into_any_element()
        };

        let mut surface = div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(self.render_header(palette, tokens, presentation, window, cx));
        if show_quick_bar {
            surface = surface.child(self.render_quick_bar(palette, tokens, cx));
        }
        if let Some(warning) = catalog_warning {
            surface = surface.child(
                Alert::error("catalog-warning", warning)
                    .banner()
                    .flex_none()
                    .border_0()
                    .border_b_1()
                    .border_color(tokens.line)
                    .bg(tokens.surface)
                    .px(px(16.))
                    .py(px(8.))
                    .text_size(px(12.))
                    .text_color(tokens.danger),
            );
        }
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(body);
        // Root-level window commands such as "Window Management Settings"
        // execute without entering the windows feature mode, yet still open
        // the shared window-action popover. Anchor it to the expanded body
        // regardless of which surface owns the body.
        #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
        let body = body.when_some(self.local.window_menu.as_ref(), |el, menu| {
            el.child(crate::window_surface::panel(self, menu, palette, cx))
        });
        surface = surface.child(body);
        if let Some(notice) = self.local.collection_notice.as_ref() {
            surface = surface.child(
                div()
                    .absolute()
                    .left(px(16.))
                    .bottom(px(48.))
                    .max_w(px(380.))
                    .child(
                        Alert::info("collection-notice", notice.clone())
                            .small()
                            .rounded(px(11.))
                            .border_1()
                            .border_color(tokens.line)
                            .bg(tokens.surface)
                            .text_size(px(12.))
                            .text_color(tokens.muted),
                    ),
            );
        }
        let actions_focused = self.actions_focus.is_focused(window);
        surface =
            surface.child(self.render_footer(tokens, status_text.to_owned(), actions_focused, cx));
        surface
    }

    #[cfg(windows)]
    fn render_window_editor_shell(
        &mut self,
        palette: Palette,
        tokens: Tokens,
        window: &mut Window,
        cx: &mut Context<Self>,
        status_text: &str,
    ) -> Div {
        let header = self.render_header(palette, tokens, Presentation::Expanded, window, cx);
        let Some(editor) = self.local.window_config.editor.as_ref() else {
            return div().child(header);
        };
        let editor_body = crate::window_editor::render(self, editor, palette, window, cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .child(editor_body),
            )
            .child(self.render_footer(
                tokens,
                status_text.to_owned(),
                self.actions_focus.is_focused(window),
                cx,
            ))
    }

    fn render_form_window(
        &self,
        form: &FeatureForm,
        palette: Palette,
        tokens: Tokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let kind_label = if form.is_snippet() {
            "snippets"
        } else {
            "scripts"
        };
        let title = form.title().to_lowercase();
        let step = if title.contains("duplicate") {
            "duplicate"
        } else if title.contains("edit") {
            "edit"
        } else {
            "new"
        };
        let header = div()
            .h(px(design::HEADER_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(16.))
            .border_b_1()
            .border_color(tokens.line)
            .child(logo_mark(24., tokens.accent))
            .child(
                div()
                    .flex()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(17.))
                    .line_height(px(26.))
                    .child(div().text_color(tokens.muted).child(kind_label))
                    .child(div().text_color(tokens.faint).child("›"))
                    .child(div().text_color(tokens.ink).child(step)),
            );
        let body = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(collection_editor::render(self, window, palette, cx));
        let save_label = if form.is_snippet() {
            "Save Snippet"
        } else {
            "Save Script"
        };
        let cancel = crate::launcher_view::control("form-cancel", palette, cx)
            .h(px(26.))
            .px(px(8.))
            .rounded(px(10.))
            .font_family(visual::MONO)
            .text_size(px(11.5))
            .text_color(tokens.faint)
            .cursor_pointer()
            .child("Esc cancel")
            .on_click(cx.listener(|this, _, window, cx| {
                this.cancel_collection_editor(window, cx);
            }));
        let save_variant = ButtonCustomVariant::new(cx)
            .color(tokens.accent)
            .foreground(tokens.on_accent)
            .hover(tokens.accent_strong)
            .hover_foreground(tokens.on_accent)
            .active(tokens.accent_strong)
            .shadow(false);
        let save = Button::new("form-save")
            .custom(save_variant)
            .h(px(32.))
            .px(px(14.))
            .rounded(px(12.))
            .bg(tokens.accent)
            .text_color(tokens.on_accent)
            .cursor_pointer()
            .focus_ring(false)
            .tab_stop(false)
            .on_click(cx.listener(|this, _, window, cx| {
                this.save_form(window, cx);
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(save_label)
                    .child(
                        div()
                            .rounded(px(6.))
                            .bg(tokens.on_accent.opacity(0.16))
                            .px(px(6.))
                            .py(px(2.))
                            .font_family(visual::MONO)
                            .font_weight(FontWeight::NORMAL)
                            .text_size(px(10.5))
                            .line_height(px(13.))
                            .child("Ctrl S"),
                    ),
            );
        let footer = div()
            .h(px(design::FORM_FOOTER_HEIGHT))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .px(px(16.))
            .border_t_1()
            .border_color(tokens.line)
            .child(cancel)
            .child(save);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .child(footer)
    }

    fn root_preview(
        &self,
        palette: Palette,
        tokens: Tokens,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let Some(command) = self.engine.selected() else {
            return empty_message(
                "No result selected",
                "Type to search applications, commands and files.",
                tokens,
            );
        };
        let presentation = result_presentation::command(command);
        let subtitle = command
            .subtitle
            .clone()
            .filter(|subtitle| !subtitle.trim().is_empty())
            .unwrap_or_else(|| presentation.category.to_owned());
        let detail = match &command.kind {
            CommandKind::Application { path } => path.clone(),
            CommandKind::Quicklink { url } => url.clone(),
            CommandKind::Feature { namespace } => {
                format!("Local feature command · {namespace}")
            }
            CommandKind::Builtin(_) => "Built-in ansa command".to_owned(),
        };
        let artwork = self.result_artwork(command, 56., palette, window, cx);
        let favorite = self.engine.signals().is_favorite(&command.id);
        let kind_label = command.kind.label();
        let content = div()
            .id("root-preview")
            .size_full()
            .overflow_y_scroll()
            .p(px(24.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.))
                    .child(artwork)
                    .child(
                        div()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(20.))
                                    .line_height(px(26.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tokens.ink)
                                    .child(command.title.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.))
                                    .line_height(px(18.))
                                    .text_color(tokens.muted)
                                    .child(subtitle),
                            ),
                    ),
            )
            .child(
                div()
                    .mt(px(20.))
                    .text_size(px(13.5))
                    .line_height(px(21.))
                    .text_color(tokens.muted)
                    .child(detail),
            )
            .child(
                div()
                    .mt(px(20.))
                    .pt(px(16.))
                    .border_t_1()
                    .border_color(tokens.line)
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(meta_line("Type", presentation.category, tokens))
                    .when(kind_label != presentation.category, |el| {
                        el.child(meta_line("Kind", kind_label, tokens))
                    })
                    .when_some(command.alias.as_ref(), |el, alias| {
                        el.child(meta_line("Alias", alias.clone(), tokens))
                    })
                    .child(meta_line(
                        "Favorites",
                        if favorite {
                            "Pinned to Favorites"
                        } else {
                            "Not pinned"
                        },
                        tokens,
                    )),
            );
        div().size_full().flex().flex_col().child(content)
    }

    fn root_action_grid(
        &self,
        palette: Palette,
        tokens: Tokens,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let _ = palette;
        let command = self.engine.selected()?.clone();
        let presentation = result_presentation::command(&command);
        let mut buttons = Vec::new();
        let mut index = 0;
        buttons.push(action_button(
            ("root-action", index),
            index,
            presentation.primary.unwrap_or("Run"),
            presentation.glyph,
            true,
            false,
            tokens,
            cx,
            cx.listener(|this, _, window, cx| {
                this.execute_primary(window, cx);
            }),
        ));
        index += 1;
        if let Some(copy) = result_presentation::copy_action(&command) {
            buttons.push(action_button(
                ("root-action", index),
                index,
                copy,
                Icon::Copy,
                false,
                false,
                tokens,
                cx,
                cx.listener(|this, _, window, cx| {
                    this.copy_target(window, cx);
                }),
            ));
            index += 1;
        }
        if self.can_favorite(&command) {
            let id = command.id.clone();
            let favorite = self.engine.signals().is_favorite(&id);
            buttons.push(action_button(
                ("root-action", index),
                index,
                if favorite {
                    "Remove from Favorites"
                } else {
                    "Add to Favorites"
                },
                Icon::Pin,
                false,
                false,
                tokens,
                cx,
                cx.listener(move |this, _, _, cx| {
                    this.change_favorite(&id, 0, cx);
                    cx.notify();
                }),
            ));
            index += 1;
        }
        buttons.push(action_button(
            ("root-action", index),
            index,
            "All actions",
            Icon::Layers,
            false,
            false,
            tokens,
            cx,
            cx.listener(|this, _, window, cx| {
                this.toggle_actions(window, cx);
            }),
        ));
        Some(action_area(tokens, buttons, cx))
    }

    fn calculator_surface(
        &self,
        palette: Palette,
        tokens: Tokens,
        calculation: Option<String>,
        unit: Option<&'static str>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let _ = palette;
        let query = self.engine.query().to_owned();
        if let Some(value) = calculation {
            let left = div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(group_label("Result", tokens))
                .child(
                    div()
                        .relative()
                        .w_full()
                        .px(px(8.))
                        .child(
                            div()
                                .absolute()
                                .left(px(8.))
                                .top(px(13.))
                                .bottom(px(13.))
                                .w(px(2.))
                                .rounded(px(1.))
                                .bg(tokens.accent),
                        )
                        .child(
                            ListItem::new("calculator-result-row")
                                .selected(true)
                                .h(px(50.))
                                .w_full()
                                .px(px(12.))
                                .py(px(0.))
                                .rounded(px(12.))
                                .child(
                                    div()
                                        .w_full()
                                        .flex()
                                        .items_center()
                                        .gap(px(12.))
                                        .child(tile_box(Icon::Calculator, 28., tokens))
                                        .child(
                                            div()
                                                .flex_1()
                                                .min_w(px(0.))
                                                .flex()
                                                .flex_col()
                                                .child(
                                                    div()
                                                        .truncate()
                                                        .text_size(px(14.))
                                                        .line_height(px(19.))
                                                        .text_color(tokens.ink)
                                                        .child(value.clone()),
                                                )
                                                .child(
                                                    div()
                                                        .truncate()
                                                        .text_size(px(12.))
                                                        .line_height(px(16.))
                                                        .text_color(tokens.faint)
                                                        .child(query.clone()),
                                                ),
                                        )
                                        .when_some(unit, |el, unit| {
                                            el.child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(tokens.faint)
                                                    .child(unit),
                                            )
                                        }),
                                ),
                        ),
                );
            let preview = div()
                .size_full()
                .flex()
                .flex_col()
                .justify_center()
                .p(px(28.))
                .child(
                    div()
                        .truncate()
                        .font_family(visual::MONO)
                        .text_size(px(15.))
                        .line_height(px(20.))
                        .text_color(tokens.muted)
                        .child(query.clone()),
                )
                .child(
                    div()
                        .mt(px(12.))
                        .font_family(visual::MONO)
                        .text_size(px(60.))
                        .line_height(px(60.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tokens.ink)
                        .child(value.clone()),
                )
                .when_some(unit, |el, unit| {
                    el.child(
                        div()
                            .mt(px(14.))
                            .text_size(px(12.5))
                            .text_color(tokens.faint)
                            .child(format!("Unit: {unit}")),
                    )
                })
                .child(
                    div()
                        .mt(px(16.))
                        .text_size(px(12.))
                        .text_color(tokens.faint)
                        .child("Enter copies the result"),
                );
            let buttons = vec![
                action_button(
                    ("calc-action", 0usize),
                    0,
                    "Copy result",
                    Icon::Copy,
                    true,
                    false,
                    tokens,
                    cx,
                    cx.listener(|this, _, window, cx| {
                        this.execute_primary(window, cx);
                    }),
                ),
                action_button(
                    ("calc-action", 1usize),
                    1,
                    "Copy expression",
                    Icon::Copy,
                    false,
                    false,
                    tokens,
                    cx,
                    cx.listener(|this, _, window, cx| {
                        this.copy_target(window, cx);
                    }),
                ),
            ];
            let right = preview_column(preview, Some(action_area(tokens, buttons, cx)));
            split_layout(left, right, tokens.line).h_full().min_h_0()
        } else if query.trim() == "=" {
            let left = empty_message(
                "Type a calculation",
                "Try 1440 / 16, or = 10 km to mi for units.",
                tokens,
            );
            let preview = div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.))
                .px(px(24.))
                .text_center()
                .child(tile_box(Icon::Calculator, 56., tokens))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(tokens.ink)
                        .child("Maths, units, currency, time zones…"),
                )
                .child(
                    div()
                        .max_w(px(320.))
                        .text_size(px(12.5))
                        .line_height(px(19.))
                        .text_color(tokens.faint)
                        .child("Type an expression after = to calculate. Enter copies the result."),
                );
            split_layout(
                div().flex_1().min_h_0().flex().flex_col().child(left),
                div().flex_1().min_h_0().flex().flex_col().child(preview),
                tokens.line,
            )
            .h_full()
        } else if let Some(error) = error {
            let alert = Alert::error(
                "calculator-error",
                format!(
                    "{error} — Use numbers, + − * / ^ % and parentheses. Type = before units or constants. Enter will not launch a command."
                ),
            )
            .title("Cannot calculate")
            .large()
            .max_w(px(480.));
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(24.))
                .child(alert)
        } else {
            empty_message(
                "Type a calculation",
                "Enter an expression to see the result.",
                tokens,
            )
        }
    }

    fn emoji_surface(
        &self,
        palette: Palette,
        tokens: Tokens,
        emoji_count: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let _ = palette;
        if let Some(error) = &self.emoji_error {
            let alert = Alert::error("emoji-error", error.clone())
                .title("Emoji search failed")
                .large()
                .max_w(px(480.));
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(24.))
                .child(alert);
        }
        if self.emoji_results.is_empty() {
            return div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .child(empty_message(
                    "No emoji matched",
                    "Try emoji smile, emoji heart, or type emoji alone to browse.",
                    tokens,
                ));
        }
        let list = uniform_list(
            "emoji-results",
            emoji_count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                let palette = Palette::for_window(this.light, this.glass);
                let tokens = Tokens::new(palette);
                range
                    .map(|index| {
                        let hit = &this.emoji_results[index];
                        let selected = this.emoji_selected == index;
                        let grapheme = hit.grapheme.clone();
                        let name = hit.name.clone();
                        let accessible_name = hit.accessible_name.clone();
                        let row_id = SharedString::from(format!("emoji-row:{index}"));
                        let body_id = SharedString::from(format!("emoji-body:{index}"));
                        let body = ListItem::new(body_id)
                            .selected(selected)
                            .cursor_pointer()
                            .accessibility_label(accessible_name.clone())
                            .size_full()
                            .px(px(12.))
                            .py(px(0.))
                            .rounded(px(12.))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if this.is_composing(cx)
                                    || this.emoji_query.is_none()
                                    || index >= this.emoji_results.len()
                                {
                                    return;
                                }
                                this.emoji_selected = index;
                                #[cfg(feature = "upstream-candidate")]
                                {
                                    compat::focus(window, &this.input.focus_handle(cx), cx);
                                    cx.notify();
                                }
                                #[cfg(not(feature = "upstream-candidate"))]
                                {
                                    let _ = window;
                                    this.copy_emoji(cx);
                                }
                            }))
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .w(px(40.))
                                            .text_size(px(24.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(grapheme),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .flex()
                                            .flex_col()
                                            .child(
                                                div()
                                                    .truncate()
                                                    .text_size(px(14.))
                                                    .text_color(tokens.ink)
                                                    .child(name),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(tokens.faint)
                                                    .truncate()
                                                    .child(accessible_name.clone()),
                                            ),
                                    ),
                            );
                        div()
                            .id(row_id)
                            .relative()
                            .h(px(50.))
                            .px(px(8.))
                            .when(selected, |el| {
                                el.child(
                                    div()
                                        .absolute()
                                        .left(px(8.))
                                        .top(px(13.))
                                        .bottom(px(13.))
                                        .w(px(2.))
                                        .rounded(px(1.))
                                        .bg(tokens.accent),
                                )
                            })
                            .child(body)
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.emoji_scroll)
        .size_full();
        let left = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(list);
        let selected = self
            .emoji_results
            .get(self.emoji_selected.min(emoji_count.saturating_sub(1)));
        let preview = selected.map_or_else(
            || empty_message("Select an emoji", "Choose an emoji to preview it.", tokens),
            |hit| {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(64.))
                            .line_height(px(72.))
                            .child(hit.grapheme.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(20.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens.ink)
                            .child(hit.name.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(tokens.muted)
                            .child(hit.accessible_name.clone()),
                    )
            },
        );
        let buttons = vec![action_button(
            ("emoji-action", 0usize),
            0,
            "Copy Emoji",
            Icon::Copy,
            true,
            false,
            tokens,
            cx,
            cx.listener(|this, _, window, cx| {
                this.execute_primary(window, cx);
            }),
        )];
        let right = preview_column(preview, Some(action_area(tokens, buttons, cx)));
        split_layout(left, right, tokens.line).h_full().min_h_0()
    }
}

fn meta_line(label: &'static str, value: impl Into<SharedString>, tokens: Tokens) -> Div {
    div()
        .w_full()
        .flex()
        .justify_between()
        .gap(px(16.))
        .text_size(px(12.5))
        .line_height(px(18.))
        .child(div().text_color(tokens.faint).child(label))
        .child(
            div()
                .min_w(px(0.))
                .truncate()
                .text_color(tokens.muted)
                .child(value.into()),
        )
}

fn query_route_is_calculator(query: &str) -> bool {
    matches!(route_query(query), QueryRoute::Calculator(_))
}
