//! Main launcher window view: Liquid Glass shell, home, results, feature
//! surfaces, forms, overlays and the first-run setup card.

use ansa_core::action_panel::PanelTarget;
use ansa_domain::{Command, CommandKind};
use rune::{
    BackdropBlur, Color, Cursor, Cx, El, MaterialParams, ScrollSpec, SurfaceFit, SystemMaterial,
    TextStyle, Tx, col, el, icon, row, spacer, text, text_input,
};

use ansa_extensions::{ExtensionAction, ExtensionLogo, ExtensionResult, InstalledExtension};

use super::centered_icon;
use crate::Launcher;
use crate::extensions::{ExtensionConsoleKind, ExtensionMode, ExtensionView};
use crate::features::{FeatureKind, FeatureMode, MAX_CLIPBOARD_PREVIEW_CHARS, quote_arguments};
use crate::icon_tile::glyph_tile;
use crate::icons::Icon;
use crate::platform_ui;
use crate::setup::{step_body, step_title};
use crate::theme::{
    self, CAPTURE_CORNER_RADIUS, CARD_RADIUS, CHIP_RADIUS, CLEAR, CONTROL_RADIUS, CORNER_RADIUS,
    FLOATING_FOOTER_CLEARANCE, FLOATING_FOOTER_FADE, FLOATING_FOOTER_INSET, HEADER_HEIGHT,
    KEYCAP_RADIUS, MODAL_RADIUS, ROW_HEIGHT, ROW_RADIUS, SHELL_MARGIN, Theme, WIDTH,
};
use crate::views::clipboard::{
    ClipboardKind, ClipboardMode, ClipboardStatus, ClipboardTypeFilter, ImagePreview, LinkPreview,
    LinkPreviewStatus,
};
use crate::views::scripts::{ConsoleStream, ScriptsMode};
use crate::views::snippets::SnippetMode;

fn sans(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight)
}

fn mono(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).mono()
}

fn logo_style(size: f32) -> TextStyle {
    // Micro 5 advances every glyph by 4 grid units while the brace ink is 3
    // units wide, leaving one unit of trailing space. One unit is 1/11 em
    // (150/1650 font units); cancelling it and overlapping slightly closes the
    // antialiased seam so "{}" reads as the 6x6 app-icon mark.
    TextStyle::new(size, 400.0)
        .family(rune::Family::Named("Micro 5"))
        .lh(34.0)
        .tracking(-(size / 11.0 + 0.9))
}

/// Upper bound on rendered search result rows. Short single-character queries can
/// match hundreds of commands; building every row would visibly stall the first keystroke.
pub(crate) const MAX_SEARCH_RESULTS: usize = 24;

pub(super) fn keycap(label: &str, t: Theme) -> El {
    t.control(row(), t.tile, t.border)
        .h(20.0)
        .min_w(20.0)
        .px(5.0)
        .center()
        .radius(KEYCAP_RADIUS)
        .child(text(label).font(mono(10.0, 500.0)).color(t.muted_text))
}

fn ghost_button<F>(key: &'static str, label: &'static str, t: Theme, f: F) -> El
where
    F: Fn(&mut Launcher, &mut Tx) + 'static,
{
    t.control(row(), t.tile, t.border)
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .hit()
        .h(28.0)
        .px(11.0)
        .center()
        .gap(5.0)
        .radius(CONTROL_RADIUS)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| f(s, tx))
        .child(text(label).font(sans(12.0, 550.0)).color(t.text))
}

fn action_button<F>(
    key: &'static str,
    label: impl Into<String>,
    t: Theme,
    primary: bool,
    f: F,
) -> El
where
    F: Fn(&mut Launcher, &mut Tx) + 'static,
{
    let label = label.into();
    let fill = if primary { t.accent_fill() } else { t.tile };
    let ink = if primary { t.on_accent } else { t.text };
    let border = if primary { CLEAR } else { t.border };
    t.control(row(), fill, border)
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .hit()
        .h(30.0)
        .px(12.0)
        .center()
        .radius(CONTROL_RADIUS)
        .hover(if primary { t.accent_strong } else { t.hover })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| f(s, tx))
        .child(text(label).font(sans(12.0, 600.0)).color(ink))
}

fn icon_button<F>(
    key: &'static str,
    label: &'static str,
    glyph: Icon,
    t: Theme,
    scale: f32,
    f: F,
) -> El
where
    F: Fn(&mut Launcher, &mut Tx) + 'static,
{
    let surface = if t.glass && key != "header-settings" {
        t.control(el(), t.tile, t.border)
    } else {
        el().fill(CLEAR)
    };
    surface
        .key(key)
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .hit()
        .size(30.0, 30.0)
        .center()
        .radius(CONTROL_RADIUS)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| f(s, tx))
        .child(centered_icon(glyph, 30.0, 16.0, t.muted_text, scale))
}

fn layout_region_tile(
    region: ansa_platform_api::window::management::Region,
    size: f32,
    t: &Theme,
) -> El {
    let [x, y, w, h] = region.normalized();
    let frame_w = (size * 0.68).round();
    let frame_h = (size * 0.52).round();
    let inset = 2.0;
    let area_w = (frame_w - 2.0 * inset).max(1.0);
    let area_h = (frame_h - 2.0 * inset).max(1.0);
    let rx = inset + area_w * x;
    let ry = inset + area_h * y;
    let rw = (area_w * w).clamp(2.5, area_w);
    let rh = (area_h * h).clamp(2.5, area_h);
    el().size(size, size)
        .center()
        .radius((size * 0.28).clamp(7.0, 11.0))
        .continuous_corners()
        .fill(t.tile)
        .border(1.0, t.border)
        .child(
            el().size(frame_w, frame_h)
                .radius(3.5)
                .border(1.0, t.border_strong)
                .child(
                    el().pin(Some(rx), Some(ry), None, None)
                        .w(rw)
                        .h(rh)
                        .radius(2.0)
                        .fill(t.text.alpha(0.80)),
                ),
        )
}

fn window_layout_preview(
    region: ansa_platform_api::window::management::Region,
    width: f32,
    t: &Theme,
) -> El {
    let height = (width * 0.62).max(96.0);
    let pad = 18.0;
    let [x, y, w, h] = region.normalized();
    let area_w = width - 2.0 * pad;
    let area_h = height - 2.0 * pad;
    col()
        .w(width)
        .h(height)
        .radius(CARD_RADIUS)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(
            el().pin(Some(pad + area_w * x), Some(pad + area_h * y), None, None)
                .w((area_w * w).max(12.0))
                .h((area_h * h).max(10.0))
                .radius(8.0)
                .clip_rounded(8.0)
                .fill(t.selected(true))
                .border(1.0, t.border_strong)
                .child(
                    col().w_full().h_full().child(
                        row()
                            .w_full()
                            .h(18.0)
                            .px(6.0)
                            .gap(4.0)
                            .items_center()
                            .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
                            .border_layout()
                            .child(el().size(4.0, 4.0).radius(2.0).fill(t.text.alpha(0.75)))
                            .child(el().h(4.0).grow(1.0).radius(2.0).fill(t.text.alpha(0.25))),
                    ),
                ),
        )
}

fn window_toggle_control(on: bool, t: &Theme) -> El {
    let track = row()
        .size(34.0, 19.0)
        .padding(2.0)
        .radius(10.0)
        .fill(if on { t.accent } else { t.surface_raised })
        .items_center();
    let track = if on {
        track.justify_end()
    } else {
        track.justify_start()
    };
    track.child(
        el().size(15.0, 15.0)
            .radius(8.0)
            .fill(if on { t.on_accent } else { t.muted_text }),
    )
}

fn window_toggle_row<F>(key: String, label: &str, on: bool, t: &Theme, f: F) -> El
where
    F: Fn(&mut Launcher, &mut Tx) + 'static,
{
    row()
        .key(key)
        .role("switch")
        .label(label.to_owned())
        .checked(on)
        .focusable(true)
        .hit()
        .w_full()
        .h(38.0)
        .px(10.0)
        .gap(10.0)
        .items_center()
        .radius(ROW_RADIUS)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| f(s, tx))
        .child(
            text(label.to_owned())
                .font(sans(12.5, 500.0).lh(18.0))
                .color(t.text)
                .grow(1.0),
        )
        .child(window_toggle_control(on, t))
}

fn native_artwork(
    s: &Launcher,
    source: Option<&str>,
    fallback: Icon,
    size: f32,
    t: Theme,
    selected: bool,
    scale: f32,
) -> El {
    if let Some(source) = source
        && let Some(pixels) = s.icon_pixels_for(source)
    {
        return el()
            .size(size, size)
            .center()
            .child(el().size(size, size).pixels_fit(&pixels, SurfaceFit::Fit));
    }
    glyph_tile(fallback, size, t, selected, scale)
}

fn extension_logo_artwork(
    logo: ansa_extensions::ExtensionLogo,
    size: f32,
    t: &Theme,
    scale: f32,
) -> Option<El> {
    let logo_size = (size * 0.64).round();
    let target_px = (logo_size * scale).round().max(1.0) as u32;
    let pixels = crate::extension_logos::pixels(logo, t.dark, target_px)?;
    let mark = el()
        .size(logo_size, logo_size)
        .pixels_fit(pixels.as_ref(), SurfaceFit::Fit);
    let badge_size = (size * 0.55).round().clamp(17.0, 24.0);
    let badge_blur = BackdropBlur::new(6.0);
    let badge_blur = if t.dark {
        badge_blur.contrast(0.58)
    } else {
        badge_blur.brightness(0.76)
    };
    Some(
        el().size(size, size)
            .center()
            .radius((size * 0.28).clamp(6.0, 11.0))
            .continuous_corners()
            .fill(t.tile)
            .border(1.0, t.border)
            .child(mark)
            .child(
                el().key("extension-badge")
                    .pin(None, None, Some(-2.0), Some(-2.0))
                    .size(badge_size, badge_size)
                    .center()
                    .radius(badge_size * 0.5)
                    .backdrop_blur(badge_blur)
                    .child(centered_icon(
                        Icon::Puzzle,
                        badge_size,
                        badge_size * 0.65,
                        t.text,
                        scale,
                    )),
            ),
    )
}

fn command_artwork(
    s: &Launcher,
    command: &Command,
    size: f32,
    t: Theme,
    selected: bool,
    scale: f32,
) -> El {
    if command.id.as_str() == crate::daily::CAMERA_COMMAND_ID {
        return crate::views::camera::camera_badge(size, &t, scale);
    }
    if command.search_role == ansa_domain::SearchRole::WindowManagement {
        let local = command.id.local();
        let region = s
            .window_command_preview(local)
            .and_then(|operation| operation.preview())
            .or_else(|| {
                ansa_platform_api::window::management::command(local)
                    .and_then(|definition| definition.operation.preview())
            });
        if let Some(region) = region {
            return layout_region_tile(region, size, &t);
        }
    }
    if let Some(logo) = s.extensions.command_logo(&command.id)
        && let Some(artwork) = extension_logo_artwork(logo, size, &t, scale)
    {
        return artwork;
    }
    let presentation = crate::result_presentation::command(command);
    native_artwork(
        s,
        s.icon_sources.get(&command.id).map(String::as_str),
        presentation.glyph,
        size,
        t,
        selected,
        scale,
    )
}

fn selection_fill(t: Theme, glass: bool, selected: bool) -> Color {
    if selected { t.selected(glass) } else { CLEAR }
}

fn shell_margin(s: &Launcher) -> f32 {
    if s.demo && s.demo_shadow_disabled {
        0.0
    } else {
        SHELL_MARGIN
    }
}

fn shell_radius(s: &Launcher) -> f32 {
    if s.demo && s.demo_shadow_disabled {
        CAPTURE_CORNER_RADIUS
    } else {
        CORNER_RADIUS
    }
}

/// The root view function for the launcher window.
pub(crate) fn view(s: &Launcher, cx: &mut Cx<Launcher>) -> El {
    let t = Theme::new(s.light, s.glass && !cx.system_reduced_transparency());
    let effective_glass = t.glass && !s.opaque_glass;
    cx.caption_color(t.text);
    let insets = cx.chrome_insets();
    let ui_scale = cx.env().scale.max(0.1);
    let panel_height = s.launcher_height();
    let content_height = panel_height;
    let expanded = panel_height > HEADER_HEIGHT + 2.5;
    let camera_active = s.active_feature_kind() == Some(FeatureKind::Camera);
    let show_floating_actions = expanded
        && s.local.form.is_none()
        && s.setup.is_none()
        && s.detail.is_none()
        && !camera_active;

    let radius = shell_radius(s);
    let margin = shell_margin(s);
    let mut panel = col()
        .key("panel")
        .w(WIDTH)
        .h(panel_height)
        .radius(radius)
        .continuous_corners()
        .clip_rounded(radius)
        .fill(t.panel_fill(effective_glass))
        .border(
            1.0,
            if effective_glass {
                t.glass_rim
            } else {
                t.border
            },
        );

    if !(s.demo && s.demo_shadow_disabled) {
        let shadows = t.panel_shadows();
        for shadow in shadows {
            panel = panel.box_shadow(shadow);
        }
    }
    if cfg!(target_os = "macos") && effective_glass {
        panel = t.macos_window_glass(panel);
    } else if effective_glass {
        let mut params = MaterialParams::new().saturation(1.08);
        #[cfg(windows)]
        {
            params = params
                .tint(t.background)
                .tint_opacity(if t.dark { 0.66 } else { 0.06 })
                .luminosity_opacity(if t.dark { 0.62 } else { 0.38 });
        }
        #[cfg(not(windows))]
        {
            params = params.luminosity_opacity(0.58).tint_opacity(0.10);
        }
        panel = panel.system_material_with(SystemMaterial::Glass, params);
    }
    if t.glass {
        panel = t.window_sheen(panel);
    }

    // Header / search row. Open Camera is edge-to-edge and draws its own
    // compact back affordance over the preview.
    let mut content = col().key("shell").w_full().h(content_height).min_h(0.0);
    if !camera_active {
        content = content.child(header(s, &t, insets, ui_scale));
    }

    let body = if let Some(setup) = &s.setup {
        setup_card(s, setup, &t, ui_scale)
    } else if let Some(detail) = &s.detail {
        detail_panel(detail, &t)
    } else if let Some(editor) = s.window.editor.as_ref() {
        window_editor_view(s, editor, &t, ui_scale)
    } else if s.local.form.is_some() {
        form_view(s, &t)
    } else if s.ai.quick.open {
        crate::views::ai::quick_ai_surface(s, &t, ui_scale)
    } else if let Some(mode) = s.local.mode.as_ref() {
        feature_surface(s, mode, &t, ui_scale)
    } else if s.emoji_query.is_some() {
        emoji_view(s, &t)
    } else {
        root_surface(s, &t, ui_scale)
    };
    let mut body_slot = col().key("body-slot").w_full().grow(1.0).min_h(0.0);
    if show_floating_actions {
        body_slot = body_slot.clip_fade(0.0, 0.0, 0.0, FLOATING_FOOTER_FADE);
    }
    content = content.child(body_slot.child(body));

    panel = panel.child(content);

    // Floating footer buttons over the fading content.
    if show_floating_actions {
        panel = panel.child(floating_search(s, &t, ui_scale));
        if s.active_feature_kind() == Some(FeatureKind::Extensions) {
            panel = panel.child(crate::views::extension_ui::floating_footer(s, &t));
        } else {
            panel = panel.child(floating_actions(s, &t));
        }
    }

    // Overlays anchored inside the panel.
    if let Some(panel_state) = &s.panel {
        panel = panel.child(action_panel(s, panel_state, &t, ui_scale));
    }
    if s.local.clipboard_edit.is_some() {
        panel = panel.child(clipboard_editor(s, &t));
    }
    if s.local.clipboard_confirm.is_some() {
        panel = panel.child(clipboard_confirm(s, &t));
    }
    if s.local.quick_look.is_some() {
        panel = panel.child(clipboard_quick_look(s, &t, ui_scale));
    }
    if s.home.alias_target.is_some() {
        panel = panel.child(alias_editor(s, &t));
    }
    if s.local.clipboard_type_open && s.active_feature_kind() == Some(FeatureKind::Clipboard) {
        panel = panel.child(clipboard_type_menu(s, &t, ui_scale));
    }
    if s.ai.quick.open && s.ai.quick.menu.is_some() {
        panel = panel.child(crate::views::ai::quick_menu_overlay(s, &t));
    }
    if let Some(FeatureMode::Extensions(mode)) = s.local.mode.as_ref()
        && mode.filter_open
    {
        panel = panel.child(crate::views::extension_ui::filter_menu(
            s, mode, &t, ui_scale,
        ));
    }
    if matches!(
        s.local.mode.as_ref(),
        Some(FeatureMode::Extensions(mode)) if mode.login_prompt
    ) {
        panel = panel.child(spotify_login_prompt(&t));
    }
    if let Some(confirm) = &s.deeplink_confirm {
        panel = panel.child(deeplink_confirm_card(confirm, &t, ui_scale));
    }

    let mut root = el()
        .key("root")
        .w_full()
        .h_full()
        .padding(margin)
        .justify_start()
        .items_start()
        .child(panel);
    if s.ai.config.enabled {
        root = root.on_drop_files(
            |s: &mut Launcher, files: &[std::path::PathBuf], _tx: &mut Tx| {
                if s.ai.quick.open {
                    s.ai_attach_paths(files);
                }
            },
        );
    }
    root
}

fn header(s: &Launcher, t: &Theme, insets: rune::ChromeInsets, scale: f32) -> El {
    let placeholder: String = if s.ai.quick.open {
        format!("Ask AI… ({} or Tab to send)", platform_ui::enter_key())
    } else if s.setup.is_some() {
        "Setup".to_owned()
    } else if s.local.form.is_some() {
        "Editing".to_owned()
    } else if let Some(kind) = s.active_feature_kind() {
        if kind == FeatureKind::Extensions {
            s.extension_placeholder()
        } else {
            kind.placeholder(
                s.local
                    .mode
                    .as_ref()
                    .is_some_and(|mode| matches!(mode, FeatureMode::Windows(m) if m.catalog)),
            )
            .to_owned()
        }
    } else {
        "Search apps, commands, or type = to calculate".to_owned()
    };
    let mut input = text_input(&s.query, sans(17.0, 480.0).lh(26.0))
        .key("search")
        .label("Search apps, commands, or calculate")
        .single_line()
        .grow(1.0)
        .h(38.0)
        .py(6.0)
        .color(t.text)
        .placeholder(placeholder, t.muted_text)
        .on_edit(|s: &mut Launcher| &mut s.query)
        .on_input_change(|s: &mut Launcher, tx: &mut Tx| s.on_query_changed(tx));
    if s.setup.is_some()
        || s.local.mode.is_some()
        || s.local.form.is_some()
        || s.local.clipboard_edit.is_some()
    {
        input = input.read_only(true);
    }
    let leading = if s.ai.quick.open {
        icon_button(
            "ai-back",
            "Close Quick AI",
            Icon::Back,
            *t,
            scale,
            |s, tx| {
                s.close_quick_ai(tx);
            },
        )
    } else if s.local.form.is_some() {
        icon_button("form-back", "Back", Icon::Back, *t, scale, |s, tx| {
            s.close_form();
            tx.focus("search", false);
        })
    } else if s.active_feature_kind().is_some() {
        icon_button("header-back", "Back", Icon::Back, *t, scale, |s, tx| {
            if s.window.editor.is_some() {
                s.close_window_editor(tx);
            } else {
                s.leave_feature(tx);
            }
        })
    } else {
        el().size(34.0, 34.0)
            .center()
            .child(text("{}").font(logo_style(36.0)).color(t.muted_text))
    };
    let mut bar = row()
        .key("header")
        .w_full()
        .h(HEADER_HEIGHT)
        .px(16.0)
        .gap(10.0)
        .items_center()
        .window_drag();
    bar = bar.child(leading);
    if s.setup.is_none() && s.local.mode.is_none() {
        bar = bar.child(input);
    } else if s.local.form.is_some() {
        bar = bar.child(spacer());
    } else if let Some(kind) = s.active_feature_kind() {
        if kind == FeatureKind::Camera {
            bar = bar.child(
                row()
                    .key("camera-header-title")
                    .grow(1.0)
                    .items_center()
                    .child(text("Camera").font(sans(17.0, 500.0)).color(t.text)),
            );
        } else {
            let catalog = s
                .local
                .mode
                .as_ref()
                .is_some_and(|mode| matches!(mode, FeatureMode::Windows(mode) if mode.catalog));
            let feature_placeholder: String = if kind == FeatureKind::Extensions {
                s.extension_placeholder()
            } else {
                kind.placeholder(catalog).to_owned()
            };
            let mut feature_input = text_input(&s.feature_edit, sans(17.0, 480.0).lh(26.0))
                .key("feature-search")
                .label("Search feature")
                .single_line()
                .grow(1.0)
                .h(38.0)
                .py(6.0)
                .color(t.text)
                .placeholder(feature_placeholder, t.muted_text)
                .on_edit(|s: &mut Launcher| &mut s.feature_edit)
                .on_input_change(|s: &mut Launcher, _tx: &mut Tx| {
                    s.on_feature_query_changed();
                });
            if s.setup.is_some() || s.local.form.is_some() || s.window.editor.is_some() {
                feature_input = feature_input.read_only(true);
            }
            bar = bar.child(feature_input);
        }
    } else {
        bar = bar.child(
            text(if s.setup.is_some() {
                "ansa"
            } else {
                "ansa settings"
            })
            .font(sans(17.0, 500.0))
            .color(t.text),
        );
        bar = bar.child(spacer());
    }
    if s.active_feature_kind() == Some(FeatureKind::Clipboard) {
        let filter = s
            .local
            .mode
            .as_ref()
            .and_then(|mode| match mode {
                FeatureMode::Clipboard(mode) => Some(mode.type_filter()),
                _ => None,
            })
            .unwrap_or(ClipboardTypeFilter::All);
        let fill = if s.local.clipboard_type_open {
            t.selected(t.glass)
        } else {
            CLEAR
        };
        bar = bar.child(
            t.control(row(), fill, CLEAR)
                .key("clipboard-type")
                .role("button")
                .label("Filter clipboard type")
                .focusable(true)
                .hit()
                .h(30.0)
                .px(10.0)
                .gap(6.0)
                .center()
                .radius(CONTROL_RADIUS)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut Tx| {
                    s.local.clipboard_type_open = !s.local.clipboard_type_open;
                })
                .child(centered_icon(Icon::Layers, 30.0, 14.0, t.faint, scale))
                .child(
                    text(if filter == ClipboardTypeFilter::All {
                        "All Types".to_owned()
                    } else {
                        filter.label().to_owned()
                    })
                    .font(sans(12.0, 500.0))
                    .color(t.muted_text),
                )
                .child(centered_icon(Icon::ChevronDown, 30.0, 12.0, t.faint, scale)),
        );
    }
    if let Some(FeatureMode::Extensions(mode)) = s.local.mode.as_ref()
        && !mode.is_manager()
    {
        let filter_label = s.extension_filter_label();
        let open = mode.filter_open;
        bar = bar.child(
            t.control(row(), if open { t.selected(t.glass) } else { CLEAR }, CLEAR)
                .key("extension-filter")
                .role("button")
                .label(format!("Filter: {filter_label}"))
                .focusable(true)
                .hit()
                .h(30.0)
                .px(10.0)
                .gap(6.0)
                .center()
                .radius(CONTROL_RADIUS)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, _tx: &mut Tx| s.toggle_extension_filter())
                .child(centered_icon(Icon::Layers, 30.0, 13.0, t.faint, scale))
                .child(
                    text(filter_label)
                        .font(sans(12.0, 500.0))
                        .color(t.muted_text),
                )
                .child(centered_icon(Icon::ChevronDown, 30.0, 12.0, t.faint, scale)),
        );
    }
    if s.setup.is_none()
        && s.local.mode.is_none()
        && s.local.form.is_none()
        && s.detail.is_none()
        && s.emoji_query.is_none()
        && s.window.editor.is_none()
        && !s.ai.quick.open
        && s.ai.config.enabled
    {
        bar = bar.child(
            t.control(row(), CLEAR, CLEAR)
                .key("header-ask-ai")
                .role("button")
                .label("Ask AI")
                .focusable(true)
                .hit()
                .h(30.0)
                .px(8.0)
                .gap(6.0)
                .center()
                .radius(CONTROL_RADIUS)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|s: &mut Launcher, tx: &mut Tx| {
                    s.open_quick_ai("", tx);
                })
                .child(text("Ask AI").font(sans(12.0, 500.0)).color(t.muted_text))
                .child(keycap("Tab", *t)),
        );
    }
    bar = bar.child(icon_button(
        "header-settings",
        "Open Settings",
        Icon::Settings,
        *t,
        scale,
        |s, tx| s.show_settings(tx),
    ));
    let _ = insets;
    bar
}

fn root_surface(s: &Launcher, t: &Theme, scale: f32) -> El {
    let query = s.query.text.trim();
    if let ansa_core::query::QueryRoute::Calculator(result) = ansa_core::query::route_query(query) {
        return calculator_view(query, result, s, t);
    }
    if query.is_empty() {
        return home_view(s, t, scale);
    }
    results_view(s, t, scale)
}

fn split_layout(list: El, right: El, t: &Theme) -> El {
    row()
        .key("split")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            el().key("list-pane")
                .w_full()
                .h_full()
                .min_h(0.0)
                .grow(6.0)
                .shrink()
                .child(list),
        )
        .child(el().key("split-divider").w(1.0).h_full().linear_gradient(
            std::f32::consts::PI,
            [
                (0.0, t.border.alpha(0.0)),
                (0.14, t.border),
                (0.86, t.border),
                (1.0, t.border.alpha(0.0)),
            ],
        ))
        .child(
            el().key("preview-pane")
                .h_full()
                .min_h(0.0)
                .grow(5.0)
                .shrink()
                .child(right),
        )
}

fn list_shell(children: Vec<El>) -> El {
    let mut list = col()
        .key("list")
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(8.0)
        .pt(2.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(2.0);
    for child in children {
        list = list.child(child);
    }
    list
}

fn home_view(s: &Launcher, t: &Theme, scale: f32) -> El {
    let mut rows = Vec::new();
    for (index, command) in s.home.model.rows.iter().enumerate() {
        if let Some(heading) = s.home.model.heading_for(index) {
            rows.push(
                row()
                    .key(format!("home-head-{index}"))
                    .w_full()
                    .h(24.0)
                    .px(10.0)
                    .items_center()
                    .child(
                        text(heading.to_owned())
                            .font(sans(11.5, 550.0))
                            .color(t.faint),
                    ),
            );
        }
        let favorite = s
            .home
            .history
            .favorites
            .iter()
            .any(|favorite| favorite == command.id.as_str());
        rows.push(command_row(
            s,
            command,
            index == s.home_selected,
            favorite,
            t,
            scale,
        ));
    }
    if rows.is_empty() {
        rows.push(empty_state(
            "No commands yet",
            &platform_ui::open_settings_hint(),
            t,
        ));
    }
    list_shell(rows)
}

fn command_row(
    s: &Launcher,
    command: &Command,
    selected: bool,
    favorite: bool,
    t: &Theme,
    scale: f32,
) -> El {
    let presentation = crate::result_presentation::command(command);
    let index = s
        .home
        .model
        .rows
        .iter()
        .position(|row| row.id == command.id)
        .unwrap_or(0);
    let subtitle = command
        .subtitle
        .clone()
        .filter(|text| !text.trim().is_empty())
        .filter(|text| !text.eq_ignore_ascii_case(presentation.category));
    let mut body = row()
        .key(format!("home-row-{index}"))
        .role("button")
        .label(command.title.clone())
        .focusable(true)
        .hit()
        .w_full()
        .h(46.0)
        .px(10.0)
        .gap(11.0)
        .items_center()
        .radius(ROW_RADIUS)
        .fill(selection_fill(*t, s.glass, selected))
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| {
            s.home_selected = index;
            let Some(command) = s.home.model.rows.get(index).cloned() else {
                return;
            };
            s.execute_root_command(&command, tx);
        })
        .child(command_artwork(s, command, 28.0, *t, selected, scale))
        .child(
            col().grow(1.0).min_w(0.0).gap(1.0).justify_center().child(
                text(command.title.clone())
                    .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                    .color(t.text)
                    .truncate(),
            ),
        );
    if let Some(subtitle) = subtitle {
        body = body.child(
            text(subtitle)
                .font(sans(11.0, 450.0))
                .color(t.muted_text)
                .truncate()
                .max_w(260.0),
        );
    }
    if favorite {
        body = body.child(icon(Icon::Pin.rune(), 12.0).color(t.faint).opacity(0.9));
    }
    body.child(
        text(presentation.category.to_ascii_lowercase())
            .font(mono(10.0, 450.0))
            .color(t.faint),
    )
}

fn results_view(s: &Launcher, t: &Theme, scale: f32) -> El {
    let cols = col().w_full().h_full().min_h(0.0);
    let results = s.engine.results();
    let selected_index = s.engine.selected_index();
    let mut rows = Vec::new();
    if results.is_empty() {
        rows.push(empty_state(
            "No results",
            "Try a different word or type = for calculator.",
            t,
        ));
    }
    for (index, command) in results.iter().take(MAX_SEARCH_RESULTS).enumerate() {
        let selected = selected_index == Some(index);
        let presentation = crate::result_presentation::command(command);
        rows.push(
            row()
                .key(format!("result-{index}"))
                .role("button")
                .label(command.title.clone())
                .focusable(true)
                .hit()
                .w_full()
                .h(ROW_HEIGHT)
                .px(10.0)
                .gap(11.0)
                .items_center()
                .radius(ROW_RADIUS)
                .fill(selection_fill(*t, s.glass, selected))
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                    s.engine.select_index(index);
                    let Some(command) = s.engine.selected().cloned() else {
                        return;
                    };
                    s.execute_root_command(&command, tx);
                })
                .child(command_artwork(s, command, 28.0, *t, selected, scale))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .justify_center()
                        .child(
                            text(command.title.clone())
                                .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(
                                command
                                    .subtitle
                                    .clone()
                                    .filter(|value| !value.trim().is_empty())
                                    .unwrap_or_else(|| presentation.category.to_owned()),
                            )
                            .font(sans(11.0, 450.0).lh(16.0))
                            .color(t.muted_text)
                            .truncate(),
                        ),
                )
                .child(
                    text(presentation.category.to_ascii_lowercase())
                        .font(mono(10.0, 500.0))
                        .color(t.faint),
                ),
        );
    }
    let preview = match s.engine.selected() {
        Some(command) => command_preview(s, command, t, scale),
        None => empty_state("No results", "Nothing matches that query yet.", t),
    };
    cols.child(split_layout(list_shell(rows), preview, t))
}

fn command_preview(s: &Launcher, command: &Command, t: &Theme, scale: f32) -> El {
    let presentation = crate::result_presentation::command(command);
    let category = presentation.category.to_lowercase();
    let mut pane = col()
        .key("preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(18.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(12.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    pane = pane.child(
        row()
            .w_full()
            .gap(12.0)
            .items_center()
            .child(command_artwork(s, command, 44.0, *t, false, scale))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        text(command.title.clone())
                            .font(sans(18.0, 600.0))
                            .color(t.text)
                            .truncate(),
                    )
                    .child(
                        row()
                            .gap(6.0)
                            .child(text(category).font(mono(11.0, 500.0)).color(t.muted_text))
                            .child(text("·").color(t.faint))
                            .child(
                                text(presentation.primary.unwrap_or("Open").to_ascii_lowercase())
                                    .font(mono(11.0, 500.0))
                                    .color(t.muted_text),
                            ),
                    ),
            ),
    );
    if let Some(subtitle) = command
        .subtitle
        .as_ref()
        .filter(|value| !value.trim().is_empty())
    {
        pane = pane.child(
            text(subtitle.clone())
                .font(sans(13.0, 450.0))
                .color(t.muted_text)
                .wrap(),
        );
    }
    match &command.kind {
        CommandKind::Application { path } => {
            pane = pane.child(info_row("Path", path, t));
        }
        CommandKind::Quicklink { url } => {
            pane = pane.child(info_row("Target", url, t));
        }
        CommandKind::Builtin(ansa_domain::BuiltinCommand::About) => {
            pane = pane.child(
                text("Local-first keyboard launcher · Apache-2.0")
                    .font(sans(12.0, 450.0))
                    .color(t.muted_text),
            );
        }
        CommandKind::Builtin(ansa_domain::BuiltinCommand::Confetti) => {
            pane = pane.child(
                text("Dismisses the launcher and plays a brief burst of confetti across your screen.")
                    .font(sans(12.0, 450.0))
                    .color(t.muted_text)
                    .wrap(),
            );
        }
        _ => {}
    }
    if !command.keywords.is_empty() {
        let mut chips = row().w_full().gap(6.0).flex_wrap();
        for keyword in &command.keywords {
            chips = chips.child(
                row()
                    .h(22.0)
                    .px(8.0)
                    .center()
                    .radius(7.0)
                    .fill(t.tile)
                    .border(1.0, t.border)
                    .child(
                        text(keyword.clone())
                            .font(mono(10.5, 500.0))
                            .color(t.muted_text),
                    ),
            );
        }
        pane = pane.child(chips);
    }
    let _ = s;
    pane
}

fn info_row(label: &'static str, value: &str, t: &Theme) -> El {
    row()
        .w_full()
        .gap(10.0)
        .items_center()
        .child(text(label).font(mono(10.5, 500.0)).color(t.faint).w(72.0))
        .child(
            text(value.to_owned())
                .font(mono(11.5, 450.0))
                .color(t.muted_text)
                .truncate()
                .grow(1.0),
        )
}

fn calculator_view(
    query: &str,
    result: Result<ansa_core::calculator::CalcResult, ansa_core::calculator::CalcError>,
    _s: &Launcher,
    t: &Theme,
) -> El {
    let (display, is_error) = match &result {
        Ok(value) => (value.format(), false),
        Err(error) => (error.to_string(), true),
    };
    let expression = query.trim_start_matches('=').trim().to_owned();
    col()
        .key("calculator")
        .w_full()
        .h_full()
        .padding(32.0)
        .gap(8.0)
        .justify_center()
        .child(
            text(format!("= {expression}"))
                .font(mono(14.0, 450.0))
                .color(t.muted_text),
        )
        .child(
            text(display)
                .font(mono(44.0, 500.0).lh(52.0))
                .color(if is_error { t.danger } else { t.text }),
        )
        .child(
            text(if is_error {
                "Check the expression and try again.".to_owned()
            } else {
                format!("Press {} to copy the result", platform_ui::enter_key())
            })
            .font(sans(12.5, 450.0))
            .color(t.muted_text),
        )
}

fn emoji_view(s: &Launcher, t: &Theme) -> El {
    let mut pane = col()
        .key("emoji")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(16.0)
        .gap(10.0);
    pane = pane.child(
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(icon(Icon::Search.rune(), 16.0).color(t.muted_text))
            .child(
                text(format!("emoji · {} result(s)", s.emoji_results.len()))
                    .font(sans(13.0, 550.0))
                    .color(t.text),
            )
            .child(spacer())
            .child(
                text(format!("{} copies · Esc clears", platform_ui::enter_key()))
                    .font(mono(10.5, 500.0))
                    .color(t.faint),
            ),
    );
    if let Some(error) = &s.emoji_error {
        pane = pane.child(text(error.clone()).font(sans(12.0, 450.0)).color(t.danger));
    }
    let mut grid_flex = row().w_full().grow(1.0).min_h(0.0).gap(6.0).flex_wrap();
    for (index, hit) in s.emoji_results.iter().enumerate() {
        let selected = index == s.emoji_selected;
        grid_flex = grid_flex.child(
            col()
                .key(format!("emoji-{index}"))
                .role("button")
                .label(hit.accessible_name.clone())
                .focusable(true)
                .hit()
                .w(82.0)
                .h(70.0)
                .center()
                .gap(3.0)
                .radius(12.0)
                .fill(selection_fill(*t, s.glass, selected))
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, _tx: &mut Tx| {
                    s.emoji_selected = index;
                })
                .child(
                    text(hit.grapheme.clone())
                        .font(sans(26.0, 450.0))
                        .color(t.text),
                )
                .child(
                    text(hit.name.clone())
                        .font(sans(10.0, 450.0))
                        .color(t.muted_text)
                        .truncate()
                        .max_w(72.0),
                ),
        );
    }
    if s.emoji_results.is_empty() {
        grid_flex = grid_flex.child(empty_state("No emoji", "Try another emoji name.", t));
    }
    pane.child(
        el().w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .pb(FLOATING_FOOTER_CLEARANCE)
            .child(grid_flex),
    )
}

/// Continuous floating pill palette: plate fill, glass sheen, border, hover,
/// label text and keycap fill/border/text. Launcher pills resolve it directly
/// from the active Theme; camera pills interpolate their dark and light glass
/// palettes while the adaptive foreground transitions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FloatingPillPalette {
    pub(crate) fill: Color,
    pub(crate) sheen_top: Color,
    rim_top: Color,
    pub(crate) border: Color,
    pub(crate) hover: Color,
    pub(crate) text: Color,
    pub(crate) muted_text: Color,
    pub(crate) keycap_fill: Color,
    pub(crate) keycap_border: Color,
    pub(crate) keycap_text: Color,
    pub(crate) glass: bool,
}

fn lerp_pill_color(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

impl FloatingPillPalette {
    pub(crate) fn from_theme(t: &Theme, panel_open: bool) -> Self {
        let sheen_top = if t.glass {
            Color::WHITE.alpha(if t.dark { 0.12 } else { 0.52 })
        } else if t.dark {
            Color::WHITE.alpha(if panel_open { 0.09 } else { 0.06 })
        } else {
            Color::WHITE.alpha(0.45)
        };
        Self {
            fill: t.floating_fill(panel_open),
            sheen_top,
            rim_top: Color::WHITE.alpha(if t.dark { 0.34 } else { 0.76 }),
            border: if panel_open {
                t.border_strong
            } else {
                t.border
            },
            hover: t.hover,
            text: t.text,
            muted_text: t.muted_text,
            keycap_fill: t.tile,
            keycap_border: t.border,
            keycap_text: t.muted_text,
            glass: t.glass,
        }
    }

    pub(crate) fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Self {
            fill: lerp_pill_color(self.fill, other.fill, t),
            sheen_top: lerp_pill_color(self.sheen_top, other.sheen_top, t),
            rim_top: lerp_pill_color(self.rim_top, other.rim_top, t),
            border: lerp_pill_color(self.border, other.border, t),
            hover: lerp_pill_color(self.hover, other.hover, t),
            text: lerp_pill_color(self.text, other.text, t),
            muted_text: lerp_pill_color(self.muted_text, other.muted_text, t),
            keycap_fill: lerp_pill_color(self.keycap_fill, other.keycap_fill, t),
            keycap_border: lerp_pill_color(self.keycap_border, other.keycap_border, t),
            keycap_text: lerp_pill_color(self.keycap_text, other.keycap_text, t),
            glass: if t >= 0.5 { other.glass } else { self.glass },
        }
    }
}

fn keycap_styled(label: &str, fill: Color, border: Color, text_color: Color) -> El {
    row()
        .h(20.0)
        .min_w(20.0)
        .px(5.0)
        .center()
        .radius(6.0)
        .fill(fill)
        .border(1.0, border)
        .child(text(label).font(mono(10.0, 500.0)).color(text_color))
}

/// Shared floating footer pill styling used by the launcher search/actions
/// buttons and the Open Camera status/take-photo/actions pills.
pub(crate) fn floating_pill_with_palette(
    key: &'static str,
    label: String,
    palette: FloatingPillPalette,
) -> El {
    let pill = row()
        .key(key)
        .label(label)
        .h(36.0)
        .px(12.0)
        .gap(7.0)
        .center()
        .radius(18.0);
    let pill = if palette.glass {
        pill.continuous_corners()
            .fill(palette.fill)
            .backdrop_blur(BackdropBlur::new(16.0).saturate(1.08))
            .gradient(palette.sheen_top, Color::WHITE.alpha(0.0))
            .border_gradient(1.0, palette.rim_top, palette.border)
    } else {
        pill.fill(palette.fill)
            .gradient(palette.sheen_top, Color::WHITE.alpha(0.0))
            .border(1.0, palette.border)
    };
    pill.box_shadow(rune::Shadow {
        x: 0.0,
        y: 4.0,
        blur: 16.0,
        spread: -2.0,
        color: Color::BLACK.alpha(if palette.glass { 0.22 } else { 0.32 }),
        inset: false,
    })
    .hover(palette.hover)
}

pub(crate) fn floating_pill(key: &'static str, label: String, panel_open: bool, t: &Theme) -> El {
    floating_pill_with_palette(key, label, FloatingPillPalette::from_theme(t, panel_open))
}

fn floating_search(s: &Launcher, t: &Theme, scale: f32) -> El {
    let (glyph, label): (Icon, String) = if s.window.editor.is_some() {
        (Icon::WindowLayout, "Window Editor".to_owned())
    } else if let Some(kind) = s.active_feature_kind() {
        match kind {
            FeatureKind::Clipboard => (Icon::ClipboardList, "Search Clipboard".to_owned()),
            FeatureKind::Snippets => (Icon::Documents, "Search Snippets".to_owned()),
            FeatureKind::Scripts => (Icon::Terminal, "Search Scripts".to_owned()),
            FeatureKind::Windows => {
                let catalog =
                    s.local.mode.as_ref().is_some_and(
                        |mode| matches!(mode, FeatureMode::Windows(mode) if mode.catalog),
                    );
                if catalog {
                    (Icon::WindowLayout, "Search Layouts".to_owned())
                } else {
                    (Icon::Windows, "Search Windows".to_owned())
                }
            }
            FeatureKind::Extensions => crate::views::extension_ui::search_pill(s),
            FeatureKind::Camera => (Icon::Aperture, "Camera".to_owned()),
        }
    } else if s.emoji_query.is_some() {
        (Icon::Search, "Search emoji".to_owned())
    } else {
        (Icon::Search, "Search ansa".to_owned())
    };
    let panel_open = s.panel.is_some();
    floating_pill("floating-search", label.clone(), panel_open, t)
        .role("button")
        .focusable(true)
        .hit()
        .pin(
            Some(FLOATING_FOOTER_INSET),
            None,
            None,
            Some(FLOATING_FOOTER_INSET),
        )
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut Launcher, tx: &mut Tx| {
            if s.active_feature_kind().is_some() {
                s.feature_edit.focused = true;
                tx.focus("feature-search", false);
            } else {
                s.query.focused = true;
                tx.focus("search", false);
            }
        })
        .child(centered_icon(glyph, 36.0, 15.0, t.muted_text, scale))
        .child(text(label).font(sans(12.0, 500.0).lh(18.0)).color(t.text))
}

/// The standard Actions floating pill without placement, shared by the
/// launcher and the Open Camera surface so both use the exact same button.
pub(crate) fn floating_actions_button_with_palette(palette: FloatingPillPalette) -> El {
    let keys = platform_ui::action_keycaps();
    floating_pill_with_palette("footer-actions", "Actions".to_owned(), palette)
        .role("button")
        .focusable(true)
        .hit()
        .cursor(Cursor::Pointer)
        .on_press(|s: &mut Launcher, tx: &mut Tx| {
            if s.ai.quick.open {
                crate::ai::toggle_quick_menu(s, Some(crate::ai::QuickMenu::Actions));
            } else {
                crate::input::toggle_actions(s, tx);
            }
        })
        .child(
            text("Actions")
                .font(sans(12.0, 500.0).lh(18.0))
                .color(palette.text),
        )
        .child(
            row()
                .gap(4.0)
                .items_center()
                .child(keycap_styled(
                    keys[0],
                    palette.keycap_fill,
                    palette.keycap_border,
                    palette.keycap_text,
                ))
                .child(keycap_styled(
                    keys[1],
                    palette.keycap_fill,
                    palette.keycap_border,
                    palette.keycap_text,
                )),
        )
}

pub(crate) fn floating_actions_button(s: &Launcher, t: &Theme) -> El {
    let panel_open = s.panel.is_some() || (s.ai.quick.open && s.ai.quick.menu.is_some());
    floating_actions_button_with_palette(FloatingPillPalette::from_theme(t, panel_open))
}

fn floating_actions(s: &Launcher, t: &Theme) -> El {
    floating_actions_button(s, t).pin(
        None,
        None,
        Some(FLOATING_FOOTER_INSET),
        Some(FLOATING_FOOTER_INSET),
    )
}

fn empty_state(title: &str, body: &str, t: &Theme) -> El {
    empty_state_with_icon(Icon::Search, title, body, t)
}

fn empty_state_with_icon(glyph: Icon, title: &str, body: &str, t: &Theme) -> El {
    col()
        .w_full()
        .grow(1.0)
        .center()
        .gap(8.0)
        .padding(24.0)
        .child(
            el().size(48.0, 48.0)
                .center()
                .radius(14.0)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(icon(glyph.rune(), 24.0).color(t.faint)),
        )
        .child(
            text(title.to_owned())
                .font(sans(15.0, 600.0))
                .color(t.text)
                .align(rune::Align::Center),
        )
        .child(
            text(body.to_owned())
                .font(sans(12.0, 450.0).lh(18.0))
                .color(t.muted_text)
                .wrap()
                .align(rune::Align::Center)
                .max_w(430.0),
        )
}

fn feature_surface(s: &Launcher, mode: &FeatureMode, t: &Theme, scale: f32) -> El {
    match mode {
        FeatureMode::Clipboard(clipboard) => clipboard_surface(s, clipboard, t, scale),
        FeatureMode::Snippets(snippets) => snippets_surface(s, snippets, t, scale),
        FeatureMode::Scripts(scripts) => scripts_surface(s, scripts, t, scale),
        FeatureMode::Windows(windows) => windows_surface(s, windows, t, scale),
        FeatureMode::Extensions(extensions) => extensions_surface(s, extensions, t, scale),
        FeatureMode::Camera(camera) => crate::views::camera::camera_surface(s, camera, t, scale),
    }
}

fn installed_extension_artwork(
    extension: &InstalledExtension,
    size: f32,
    t: &Theme,
    selected: bool,
    scale: f32,
) -> El {
    extension
        .logo()
        .and_then(|logo| extension_logo_artwork(logo, size, t, scale))
        .unwrap_or_else(|| {
            glyph_tile(
                catalog_glyph(extension.icon.as_deref()),
                size,
                *t,
                selected,
                scale,
            )
        })
}

fn extension_action_glyph(action: &ExtensionAction) -> Icon {
    match action {
        ExtensionAction::OpenUrl { .. } => Icon::Link,
        ExtensionAction::OpenUri { .. } => Icon::Play,
        ExtensionAction::Copy { .. } => Icon::Copy,
        ExtensionAction::Run { .. } => Icon::Terminal,
        ExtensionAction::Remote { .. } => Icon::Search,
        ExtensionAction::SaveColor { .. } => Icon::Pin,
        ExtensionAction::Media { .. } => Icon::Play,
        ExtensionAction::SpotifyLogin => Icon::Open,
        ExtensionAction::SpotifyLogout => Icon::Back,
    }
}

fn extension_state_chip(label: &str, enabled: bool, t: &Theme) -> El {
    row()
        .h(22.0)
        .px(8.0)
        .center()
        .radius(CHIP_RADIUS)
        .fill(if enabled { t.selected(false) } else { t.tile })
        .border(1.0, t.border)
        .child(
            text(label.to_owned())
                .font(mono(10.0, 500.0))
                .color(if enabled { t.text } else { t.faint }),
        )
}

fn extension_section_label(label: &str, t: &Theme) -> El {
    text(label.to_owned())
        .font(mono(10.0, 500.0))
        .color(t.faint)
}

fn extensions_surface(s: &Launcher, mode: &ExtensionMode, t: &Theme, scale: f32) -> El {
    match &mode.view {
        ExtensionView::Manager if mode.store.is_some() => {
            extension_store_surface(s, mode, t, scale)
        }
        ExtensionView::Manager => extension_manager_surface(s, mode, t, scale),
        ExtensionView::Detail { .. } => {
            crate::views::extension_ui::detail_surface(s, mode, t, scale)
        }
    }
}

fn catalog_glyph(icon: Option<&str>) -> Icon {
    match icon {
        Some("palette" | "color" | "theme") => Icon::Theme,
        Some("play" | "music" | "spotify") => Icon::Play,
        Some("code" | "github") => Icon::Code,
        Some("terminal" | "brew") => Icon::Terminal,
        Some("link" | "web") => Icon::Link,
        Some("copy") => Icon::Copy,
        Some("doc") => Icon::Doc,
        Some("search") => Icon::Search,
        Some("info") => Icon::Info,
        _ => Icon::Layers,
    }
}

fn extension_store_preview(t: &Theme, scale: f32) -> El {
    col()
        .key("extension-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(20.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(12.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(glyph_tile(Icon::Layers, 44.0, *t, false, scale))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text("Extension Store")
                                .font(sans(18.0, 650.0))
                                .color(t.text),
                        )
                        .child(
                            text("github.com/useansa/extensions")
                                .font(mono(11.0, 500.0))
                                .color(t.muted_text),
                        ),
                ),
        )
        .child(
            text(
                "Install official extensions when you need them. Each package is a self-contained folder in useansa/extensions with metadata for ansa's reviewed runtimes — no third-party code runs inside ansa.",
            )
            .font(sans(13.0, 450.0))
            .color(t.muted_text)
            .wrap(),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(extension_section_label("How it works", t))
                .child(
                    text(format!(
                        "Press {} or click Browse Extensions to load the catalog.",
                        platform_ui::enter_key()
                    ))
                        .font(sans(12.0, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                )
                .child(
                    text(format!(
                        "Choose an extension and press {} to download and install it.",
                        platform_ui::enter_key()
                    ))
                        .font(sans(12.0, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                )
                .child(
                    text("Installed extensions appear in this manager, where you can enable, disable or open them.")
                        .font(sans(12.0, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        )
}

fn extension_store_surface(s: &Launcher, mode: &ExtensionMode, t: &Theme, scale: f32) -> El {
    let Some(store) = mode.store.as_ref() else {
        return list_shell(Vec::new());
    };
    let mut rows = Vec::new();
    let toolbar = row()
        .w_full()
        .h(30.0)
        .px(10.0)
        .items_center()
        .gap(6.0)
        .child(
            text("Official extensions · github.com/useansa/extensions".to_owned())
                .font(mono(10.5, 450.0))
                .color(t.muted_text)
                .truncate()
                .grow(1.0),
        )
        .child(chip_button("store-back", "Back", *t, |s, tx| {
            s.close_extension_store();
            tx.focus("feature-search", false);
        }))
        .child(chip_button("store-refresh", "Refresh", *t, |s, _tx| {
            s.open_extension_store();
        }));
    rows.push(toolbar);
    if store.loading {
        rows.push(
            row()
                .w_full()
                .h(34.0)
                .px(12.0)
                .gap(8.0)
                .items_center()
                .child(icon(Icon::Search.rune(), 14.0).color(t.muted_text))
                .child(
                    text("Loading extension catalog from useansa/extensions…".to_owned())
                        .font(sans(12.0, 500.0))
                        .color(t.muted_text)
                        .truncate(),
                ),
        );
    }
    if let Some(notice) = &store.notice {
        rows.push(
            el().w_full().min_w(0.0).px(12.0).pt(4.0).pb(2.0).child(
                text(notice.clone())
                    .w_full()
                    .font(sans(11.5, 450.0))
                    .color(t.muted_text)
                    .wrap(),
            ),
        );
    }
    if !store.loading && !store.entries.is_empty() {
        rows.push(
            row()
                .w_full()
                .h(28.0)
                .px(12.0)
                .gap(8.0)
                .items_center()
                .child(
                    text("Available".to_owned())
                        .font(sans(11.5, 500.0))
                        .color(t.muted_text),
                )
                .child(
                    text(store.entries.len().to_string())
                        .font(sans(11.5, 450.0))
                        .color(t.faint),
                ),
        );
    }
    for (index, entry) in store.entries.iter().enumerate() {
        let selected = store.selected == index;
        let installed = s.extensions.extension(&entry.id).is_some();
        let installing = store.pending_install.as_deref() == Some(entry.id.as_str());
        let accessory = if installing {
            "Installing…"
        } else if installed {
            "Installed"
        } else {
            "Install"
        };
        rows.push(
            row()
                .key(format!("extension-store-row-{index}"))
                .role("button")
                .label(entry.name.clone())
                .focusable(true)
                .hit()
                .w_full()
                .h(52.0)
                .px(10.0)
                .gap(11.0)
                .items_center()
                .radius(ROW_RADIUS)
                .fill(selection_fill(*t, s.glass, selected))
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                    s.select_feature_row(index);
                    tx.focus("feature-search", false);
                    s.activate_extension(tx);
                })
                .child(
                    ExtensionLogo::for_catalog_id(&entry.id)
                        .and_then(|logo| extension_logo_artwork(logo, 28.0, t, scale))
                        .unwrap_or_else(|| {
                            glyph_tile(
                                catalog_glyph(entry.icon.as_deref()),
                                28.0,
                                *t,
                                selected,
                                scale,
                            )
                        }),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .justify_center()
                        .child(
                            text(entry.name.clone())
                                .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(entry.description.clone())
                                .font(sans(11.0, 450.0))
                                .color(t.faint)
                                .truncate(),
                        ),
                )
                .child(
                    col()
                        .items_end()
                        .gap(2.0)
                        .child(
                            text(accessory.to_owned())
                                .font(sans(11.5, 450.0))
                                .color(if installed { t.text } else { t.muted_text })
                                .truncate()
                                .max_w(140.0),
                        )
                        .child(
                            text(format!("v{}", entry.version))
                                .font(mono(10.0, 450.0))
                                .color(t.faint),
                        ),
                ),
        );
    }
    if !store.loading && store.entries.is_empty() {
        rows.push(empty_state_with_icon(
            Icon::Layers,
            "Extension catalog unavailable",
            store
                .notice
                .as_deref()
                .unwrap_or("No official extensions are listed yet. Press Refresh to try again."),
            t,
        ));
    }
    list_shell(rows)
}

fn extension_manager_surface(s: &Launcher, mode: &ExtensionMode, t: &Theme, scale: f32) -> El {
    let filtered = s.extensions.filter(&mode.query);
    let total = s.extensions.extensions().len();
    let enabled = s
        .extensions
        .extensions()
        .iter()
        .filter(|extension| extension.enabled)
        .count();
    let mut rows = Vec::new();
    let toolbar = row()
        .w_full()
        .h(30.0)
        .px(10.0)
        .items_center()
        .gap(6.0)
        .child(
            text(format!("{total} installed · {enabled} enabled"))
                .font(mono(10.5, 450.0))
                .color(t.muted_text)
                .truncate()
                .grow(1.0),
        )
        .child(chip_button("extensions-browse", "Browse", *t, |s, _tx| {
            s.open_extension_store();
        }))
        .child(chip_button("extensions-reload", "Reload", *t, |s, tx| {
            s.reload_extensions(tx);
        }));
    rows.push(toolbar);
    let store_selected = mode.selected == 0;
    rows.push(
        row()
            .key("extension-row-0")
            .role("button")
            .label("Browse Extensions")
            .focusable(true)
            .hit()
            .w_full()
            .h(48.0)
            .px(10.0)
            .gap(11.0)
            .items_center()
            .radius(ROW_RADIUS)
            .fill(selection_fill(*t, s.glass, store_selected))
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                s.select_feature_row(0);
                tx.focus("feature-search", false);
                s.open_extension_store();
            })
            .child(glyph_tile(Icon::Layers, 28.0, *t, store_selected, scale))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .justify_center()
                    .child(
                        text("Browse Extensions".to_owned())
                            .font(sans(13.5, if store_selected { 600.0 } else { 500.0 }))
                            .color(t.text)
                            .truncate(),
                    )
                    .child(
                        text("Install official extensions from useansa/extensions".to_owned())
                            .font(sans(11.0, 450.0))
                            .color(t.faint)
                            .truncate(),
                    ),
            )
            .child(extension_state_chip("Store", false, t)),
    );
    for (index, extension) in filtered.iter().enumerate() {
        let row_index = index + 1;
        let selected = mode.selected == row_index;
        let subtitle = format!(
            "{} · {}",
            if extension.enabled {
                "Enabled"
            } else {
                "Disabled"
            },
            extension.description
        );
        rows.push(
            row()
                .key(format!("extension-row-{row_index}"))
                .role("button")
                .label(extension.name.clone())
                .focusable(true)
                .hit()
                .w_full()
                .h(48.0)
                .px(10.0)
                .gap(11.0)
                .items_center()
                .radius(ROW_RADIUS)
                .fill(selection_fill(*t, s.glass, selected))
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                    s.select_feature_row(row_index);
                    tx.focus("feature-search", false);
                    s.activate_extension(tx);
                })
                .child(installed_extension_artwork(
                    extension, 28.0, t, selected, scale,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .justify_center()
                        .child(
                            text(extension.name.clone())
                                .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(subtitle)
                                .font(sans(11.0, 450.0))
                                .color(t.faint)
                                .truncate(),
                        ),
                )
                .child(extension_state_chip(
                    if extension.enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    },
                    extension.enabled,
                    t,
                )),
        );
    }
    if filtered.is_empty() {
        rows.push(if total == 0 {
            empty_state_with_icon(
                Icon::Layers,
                "No extensions installed",
                "Choose Browse Extensions to install official extensions from useansa/extensions, or drop a JSON manifest into the extensions folder.",
                t,
            )
        } else {
            empty_state_with_icon(
                Icon::Layers,
                "No extensions match",
                "Try another filter, or Reload to pick up manifests from disk.",
                t,
            )
        });
    }
    if let Some(notice) = &mode.notice {
        rows.push(
            el().w_full().min_w(0.0).px(12.0).py(6.0).child(
                text(notice.clone())
                    .w_full()
                    .font(sans(11.0, 450.0))
                    .color(t.muted_text)
                    .wrap(),
            ),
        );
    }
    let pane = if mode.selected == 0 {
        extension_store_preview(t, scale)
    } else {
        match filtered.get(mode.selected - 1).copied() {
            Some(extension) => extension_manager_preview(extension, t, scale),
            None => empty_state(
                "Select an extension",
                "Pick an extension to see its commands and permissions.",
                t,
            ),
        }
    };
    split_layout(list_shell(rows), pane, t)
}

fn extension_manager_preview(extension: &InstalledExtension, t: &Theme, scale: f32) -> El {
    let mut body = col().w_full().gap(14.0);
    body = body.child(
        col()
            .w_full()
            .gap(6.0)
            .child(extension_section_label("Use it", t))
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_center()
                    .flex_wrap()
                    .child(keyword_chip(&extension.id, t))
                    .child(
                        text("Type it in search, then a space, to scope directly".to_owned())
                            .font(sans(11.0, 450.0))
                            .color(t.muted_text),
                    ),
            ),
    );
    let mut commands = col().w_full().gap(7.0);
    for command in &extension.commands {
        commands = commands.child(
            col()
                .w_full()
                .gap(1.0)
                .child(
                    text(command.title.clone())
                        .font(sans(12.5, 500.0))
                        .color(t.text)
                        .truncate(),
                )
                .child(
                    text(command.subtitle.clone())
                        .font(sans(10.5, 450.0))
                        .color(t.faint)
                        .truncate(),
                ),
        );
    }
    body = body.child(
        col()
            .w_full()
            .gap(6.0)
            .child(extension_section_label("Commands", t))
            .child(commands),
    );
    let mut permissions = col().w_full().gap(4.0);
    for permission in &extension.permissions {
        permissions = permissions.child(
            row()
                .w_full()
                .gap(8.0)
                .items_start()
                .child(el().size(5.0, 5.0).mt(6.0).radius(3.0).fill(t.faint))
                .child(
                    text(permission.label().to_owned())
                        .font(sans(11.5, 450.0))
                        .color(t.muted_text)
                        .wrap()
                        .grow(1.0),
                ),
        );
    }
    body = body.child(
        col()
            .w_full()
            .gap(6.0)
            .child(extension_section_label("Permissions", t))
            .child(permissions)
            .child(
                text(if extension.is_builtin() {
                    "Official extension: installed from useansa/extensions; reviewed first-party runtime behavior."
                } else {
                    "User manifest: declarative JSON only — no code, processes or network access."
                })
                .font(sans(10.5, 450.0))
                .color(t.faint)
                .wrap(),
            ),
    );
    col()
        .key("extension-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(20.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(12.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(installed_extension_artwork(
                    extension, 44.0, t, false, scale,
                ))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(extension.name.clone())
                                .font(sans(18.0, 650.0))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            row()
                                .gap(6.0)
                                .items_center()
                                .child(
                                    text(format!(
                                        "v{} · {}",
                                        extension.version,
                                        if extension.is_builtin() {
                                            "official"
                                        } else {
                                            "user manifest"
                                        }
                                    ))
                                    .font(mono(11.0, 500.0))
                                    .color(t.muted_text),
                                )
                                .child(text("·").color(t.faint))
                                .child(
                                    text(if extension.enabled {
                                        "enabled"
                                    } else {
                                        "disabled"
                                    })
                                    .font(mono(11.0, 500.0))
                                    .color(
                                        if extension.enabled {
                                            t.text
                                        } else {
                                            t.muted_text
                                        },
                                    ),
                                ),
                        ),
                ),
        )
        .child(
            text(extension.description.clone())
                .font(sans(13.0, 450.0))
                .color(t.muted_text)
                .wrap(),
        )
        .child(
            col()
                .key("extension-preview-body")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body),
        )
}

#[allow(dead_code)]
fn extension_detail_surface(s: &Launcher, mode: &ExtensionMode, t: &Theme, scale: f32) -> El {
    let extension = mode
        .extension_id()
        .and_then(|id| s.extensions.extension(id));
    let title = extension
        .map(|extension| extension.name.clone())
        .unwrap_or_else(|| "Extension".to_owned());
    let mut rows = Vec::new();
    let status_text = if let Some(active) = &mode.active_remote {
        format!("Loading {}…", active.label)
    } else if let Some(run) = &mode.active_run {
        format!("Running {}", run.label)
    } else if mode.results.is_empty() {
        mode.notice
            .clone()
            .unwrap_or_else(|| "No results".to_owned())
    } else {
        format!(
            "{} result(s) · {} to {}",
            mode.results.len(),
            platform_ui::enter_key(),
            mode.selected_result()
                .map(|result| result.action.primary_label().to_lowercase())
                .unwrap_or_default()
        )
    };
    let mut toolbar = row()
        .w_full()
        .h(30.0)
        .px(10.0)
        .items_center()
        .gap(6.0)
        .child(
            text(status_text)
                .font(mono(10.5, 450.0))
                .color(t.muted_text)
                .truncate()
                .grow(1.0),
        );
    if mode.is_running() {
        toolbar = toolbar.child(chip_button("extension-cancel", "Cancel", *t, |s, _tx| {
            s.cancel_extension_run();
        }));
    }
    rows.push(toolbar);
    let mut last_section: Option<&str> = None;
    for (index, result) in mode.results.iter().enumerate() {
        if let Some(section) = result.section.as_deref()
            && last_section != Some(section)
        {
            rows.push(
                row().w_full().h(24.0).px(12.0).items_center().child(
                    text(section.to_owned())
                        .font(mono(10.0, 500.0))
                        .color(t.faint),
                ),
            );
            last_section = Some(section);
        }
        let selected = mode.selected == index;
        let leading = match result.swatch {
            Some([red, green, blue]) => el()
                .size(28.0, 28.0)
                .radius(8.0)
                .fill(Color::srgb_u8(red, green, blue))
                .border(1.0, t.border),
            None => glyph_tile(
                extension_action_glyph(&result.action),
                28.0,
                *t,
                selected,
                scale,
            ),
        };
        rows.push(
            row()
                .key(format!("extension-result-{index}"))
                .role("button")
                .label(result.title.clone())
                .focusable(true)
                .hit()
                .w_full()
                .h(48.0)
                .px(10.0)
                .gap(11.0)
                .items_center()
                .radius(ROW_RADIUS)
                .fill(selection_fill(*t, s.glass, selected))
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                    s.select_feature_row(index);
                    tx.focus("feature-search", false);
                    s.activate_extension(tx);
                })
                .child(leading)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .justify_center()
                        .child(
                            text(result.title.clone())
                                .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            text(result.subtitle.clone())
                                .font(sans(11.0, 450.0))
                                .color(t.faint)
                                .truncate(),
                        ),
                )
                .child(
                    text(result.badge.to_ascii_uppercase())
                        .font(mono(10.0, 500.0))
                        .color(t.faint),
                ),
        );
    }
    if mode.results.is_empty() {
        if mode.is_running() {
            rows.push(empty_state(
                "Running Homebrew…",
                "Output appears in the preview pane. Press Escape or Cancel to stop the process tree.",
                t,
            ));
        } else {
            rows.push(empty_state(
                &title,
                mode.notice
                    .as_deref()
                    .unwrap_or("No results. Type a query above."),
                t,
            ));
        }
    }
    let show_console = mode.is_running() || !mode.console.is_empty();
    let pane = if show_console {
        extension_console_preview(mode, t)
    } else if let Some(result) = mode.selected_result() {
        extension_result_preview(extension, result, mode, t, scale)
    } else {
        empty_state(
            &title,
            mode.notice
                .as_deref()
                .unwrap_or("Type above to run this extension."),
            t,
        )
    };
    split_layout(list_shell(rows), pane, t)
}

#[allow(dead_code)]
fn extension_result_preview(
    extension: Option<&InstalledExtension>,
    result: &ExtensionResult,
    mode: &ExtensionMode,
    t: &Theme,
    scale: f32,
) -> El {
    let leading = match result.swatch {
        Some([red, green, blue]) => el()
            .size(44.0, 44.0)
            .radius(12.0)
            .fill(Color::srgb_u8(red, green, blue))
            .border(1.0, t.border),
        None => glyph_tile(
            extension_action_glyph(&result.action),
            44.0,
            *t,
            false,
            scale,
        ),
    };
    let target_label = match result.action {
        ExtensionAction::Run { .. } => "Command",
        ExtensionAction::Copy { .. } => "Copies",
        ExtensionAction::OpenUri { .. } => "App link",
        ExtensionAction::OpenUrl { .. } => "Target",
        ExtensionAction::Remote { .. } => "Request",
        ExtensionAction::SaveColor { .. } => "Color",
        ExtensionAction::Media { .. } => "Media command",
        ExtensionAction::SpotifyLogin => "Spotify login",
        ExtensionAction::SpotifyLogout => "Spotify logout",
    };
    let mut pane = col()
        .key("extension-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(18.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(12.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(leading)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text(result.title.clone())
                                .font(sans(18.0, 600.0))
                                .color(t.text)
                                .truncate(),
                        )
                        .child(
                            row()
                                .gap(6.0)
                                .child(
                                    text(result.badge.to_ascii_lowercase())
                                        .font(mono(11.0, 500.0))
                                        .color(t.muted_text),
                                )
                                .child(text("·").color(t.faint))
                                .child(
                                    text(result.action.primary_label().to_ascii_lowercase())
                                        .font(mono(11.0, 500.0))
                                        .color(t.muted_text),
                                ),
                        ),
                ),
        )
        .child(
            text(result.subtitle.clone())
                .font(sans(13.0, 450.0))
                .color(t.muted_text)
                .wrap(),
        )
        .child(
            col()
                .w_full()
                .padding(14.0)
                .gap(6.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(extension_section_label("Details", t))
                .child(
                    text(result.detail.clone())
                        .font(sans(12.5, 450.0).lh(19.0))
                        .color(t.text)
                        .wrap(),
                ),
        )
        .child(
            col()
                .w_full()
                .padding(14.0)
                .gap(6.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(extension_section_label(target_label, t))
                .child(
                    text(result.target.clone())
                        .font(mono(11.5, 450.0).lh(18.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        );
    if !result.secondary_actions.is_empty() {
        let labels = result
            .secondary_actions
            .iter()
            .map(|secondary| secondary.label.clone())
            .collect::<Vec<_>>()
            .join(" · ");
        pane = pane.child(
            col()
                .w_full()
                .gap(4.0)
                .child(extension_section_label("More actions", t))
                .child(
                    text(labels)
                        .font(mono(10.5, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        );
    }
    if let Some(notice) = &mode.notice {
        pane = pane.child(
            text(notice.clone())
                .font(sans(11.5, 450.0))
                .color(t.muted_text)
                .wrap(),
        );
    }
    if let Some(extension) = extension {
        pane = pane.child(
            row()
                .w_full()
                .gap(6.0)
                .items_center()
                .child(extension_section_label("Extension", t))
                .child(
                    text(format!(
                        "{} · {} command(s) · {}",
                        extension.name,
                        extension.commands.len(),
                        if extension.enabled {
                            "enabled"
                        } else {
                            "disabled"
                        }
                    ))
                    .font(mono(10.5, 450.0))
                    .color(t.muted_text),
                ),
        );
    }
    pane
}

fn extension_console_preview(mode: &ExtensionMode, t: &Theme) -> El {
    let mut console = col().w_full().gap(2.0);
    for line in &mode.console {
        let color = match line.kind {
            ExtensionConsoleKind::Stdout => t.text,
            ExtensionConsoleKind::Stderr | ExtensionConsoleKind::Error => t.danger,
            ExtensionConsoleKind::Info => t.muted_text,
        };
        console = console.child(
            text(line.text.clone())
                .font(mono(11.5, 450.0).lh(18.0))
                .color(color)
                .wrap(),
        );
    }
    let mut header = row().w_full().gap(8.0).items_center().child(
        text(if mode.is_running() {
            "Command output · running"
        } else {
            "Command output"
        })
        .font(mono(10.5, 500.0))
        .color(t.muted_text)
        .grow(1.0),
    );
    if let Some(run) = &mode.active_run {
        header = header.child(keycap("Esc cancels", *t));
        let _ = run;
    }
    col()
        .key("extension-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(18.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(10.0)
        .child(header)
        .child(
            col()
                .key("extension-console")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec { stick_bottom: true })
                .padding(14.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(console),
        )
}
fn clipboard_type_menu(s: &Launcher, t: &Theme, scale: f32) -> El {
    let filter = s
        .local
        .mode
        .as_ref()
        .and_then(|mode| match mode {
            FeatureMode::Clipboard(mode) => Some(mode.type_filter()),
            _ => None,
        })
        .unwrap_or(ClipboardTypeFilter::All);
    let mut items = col().w_full().gap(2.0);
    for candidate in ClipboardTypeFilter::ALL {
        let selected = candidate == filter;
        items =
            items.child(
                row()
                    .key(format!("clip-type-{}", candidate.label()))
                    .role("button")
                    .label(candidate.label().to_owned())
                    .focusable(true)
                    .hit()
                    .w_full()
                    .h(30.0)
                    .px(9.0)
                    .gap(8.0)
                    .items_center()
                    .radius(CHIP_RADIUS)
                    .fill(if selected { t.selected(s.glass) } else { CLEAR })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |s: &mut Launcher, _tx: &mut Tx| {
                        s.set_clipboard_type_filter(candidate);
                    })
                    .child(
                        text(candidate.label().to_owned())
                            .font(sans(12.5, if selected { 600.0 } else { 500.0 }))
                            .color(if selected { t.text } else { t.muted_text })
                            .grow(1.0),
                    )
                    .child(
                        centered_icon(Icon::Right, 30.0, 12.0, t.text, scale)
                            .opacity(if selected { 1.0 } else { 0.0 }),
                    ),
            );
    }
    el().key("clip-type-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .hit()
        .on_press(|s: &mut Launcher, _tx: &mut Tx| {
            s.local.clipboard_type_open = false;
        })
        .child(
            t.popup(col(), 16.0)
                .key("clip-type-menu")
                .pin(None, Some(48.0), Some(54.0), None)
                .w(184.0)
                .padding(5.0)
                .gap(2.0)
                .radius(CARD_RADIUS)
                .continuous_corners()
                .box_shadow(rune::Shadow {
                    x: 0.0,
                    y: 10.0,
                    blur: 28.0,
                    spread: -4.0,
                    color: Color::BLACK.alpha(0.38),
                    inset: false,
                })
                .on_press(|_: &mut Launcher, _: &mut Tx| {})
                .child(items),
        )
}

fn clipboard_surface(s: &Launcher, mode: &ClipboardMode, t: &Theme, scale: f32) -> El {
    let mut rows = Vec::new();
    let pinned = mode.status() == &ClipboardStatus::Paused;
    let private = mode.status() == &ClipboardStatus::Private;
    let mut toolbar = row().w_full().h(30.0).px(10.0).gap(6.0).items_center();
    let state_text = if private {
        "Private mode: history is not being captured".to_owned()
    } else if pinned {
        "Capture paused".to_owned()
    } else {
        match mode.status() {
            ClipboardStatus::Idle => format!("{} item(s)", mode.visible_len()),
            ClipboardStatus::Empty => "No clipboard history matches".to_owned(),
            ClipboardStatus::Locked => "Clipboard history is locked".to_owned(),
            ClipboardStatus::Paused => "Clipboard capture is paused".to_owned(),
            ClipboardStatus::Private => "Private mode: history is not being captured".to_owned(),
            ClipboardStatus::Message(message) => message.clone(),
        }
    };
    toolbar = toolbar.child(
        text(state_text.to_owned())
            .font(mono(10.5, 450.0))
            .color(t.muted_text)
            .truncate()
            .grow(1.0),
    );
    if mode.visible_len() > 0 {
        toolbar = toolbar.child(chip_button("clip-clear", "Clear", *t, |s, _tx| {
            s.local.clipboard_confirm = Some(crate::features::ClipboardConfirm::ClearHistory)
        }));
    }
    if !private {
        toolbar = toolbar.child(chip_button(
            "clip-pause",
            if pinned { "Resume" } else { "Pause" },
            *t,
            |s, _tx| s.toggle_clipboard_pause(),
        ));
    }
    rows.push(toolbar);
    let selected_id = mode.selected().map(|row| row.id);
    let mut last_group = String::new();
    for (index, row_data) in mode.visible_rows().enumerate() {
        let selected = mode.selected_index() == Some(index) || selected_id == Some(row_data.id);
        let group = if row_data.pinned {
            "Pinned".to_owned()
        } else {
            crate::views::clipboard::day_label(row_data.captured_at, mode.now())
        };
        if group != last_group {
            rows.push(
                row()
                    .key(format!("clip-group-{group}"))
                    .w_full()
                    .h(28.0)
                    .px(10.0)
                    .items_center()
                    .child(text(group.clone()).font(sans(11.5, 550.0)).color(t.faint)),
            );
            last_group = group;
        }
        let id = row_data.id;
        let drag_kind = row_data.kind;
        let drag_fallback = row_data.preview.clone();
        let source = row_data
            .source
            .as_ref()
            .map_or("Unknown source", ansa_clipboard::SourceApp::name);
        let mut item = row()
            .key(format!("clip-row-{id}"))
            .role("button")
            .label(row_data.label.clone())
            .focusable(true)
            .hit()
            .w_full()
            .h(48.0)
            .px(10.0)
            .gap(11.0)
            .items_center()
            .radius(ROW_RADIUS)
            .fill(selection_fill(*t, s.glass, selected))
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut Launcher, _tx: &mut Tx| s.select_feature_row(index))
            .on_secondary_press(move |s: &mut Launcher, _p, _tx| s.delete_clipboard_item(id))
            .drag_out(move |s: &Launcher| clipboard_drag_item(s, id, drag_kind, &drag_fallback))
            .child(glyph_tile(
                match row_data.kind {
                    ClipboardKind::Text => Icon::Clipboard,
                    ClipboardKind::Link => Icon::Link,
                    ClipboardKind::Image => Icon::ClipboardImage,
                    ClipboardKind::Files => Icon::ClipboardFile,
                    ClipboardKind::Color => Icon::Image,
                    _ => Icon::ClipboardList,
                },
                28.0,
                *t,
                selected,
                scale,
            ))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .justify_center()
                    .child(
                        text(row_data.label.clone())
                            .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                            .color(t.text)
                            .truncate(),
                    )
                    .child(
                        text(format!(
                            "{} · {}",
                            source,
                            crate::views::clipboard::copied_label(row_data.captured_at, mode.now())
                        ))
                        .font(sans(11.0, 450.0))
                        .color(t.faint)
                        .truncate(),
                    ),
            );
        if row_data.pinned {
            item = item.child(icon(Icon::Pin.rune(), 13.0).color(t.muted_text));
        }
        rows.push(item);
    }
    if rows.len() == 1 {
        rows.push(empty_state_with_icon(
            Icon::Clipboard,
            "No clipboard entries",
            mode.type_filter().empty_hint(),
            t,
        ));
    }
    let preview = clipboard_preview_pane(s, mode, t, scale);
    split_layout(list_shell(rows), preview, t)
}

fn clipboard_drag_item(
    s: &Launcher,
    id: u64,
    kind: ClipboardKind,
    fallback: &str,
) -> Option<rune::DragItem> {
    let mut item = rune::DragItem::new();
    let mut has_payload = false;
    if let Some(cache) = s.local.drag_cache.get(&id) {
        for file in &cache.files {
            item = item.file(file.clone());
            has_payload = true;
        }
        if let Some(path) = &cache.image_path {
            item = item.file(path.clone());
            has_payload = true;
        }
        if let Some(text) = &cache.text
            && matches!(
                kind,
                ClipboardKind::Text
                    | ClipboardKind::Link
                    | ClipboardKind::Email
                    | ClipboardKind::Color
            )
        {
            item = item.text(text.clone());
            has_payload = true;
        }
    }
    if !has_payload && kind != ClipboardKind::Files {
        item = item.text(fallback.to_owned());
        has_payload = true;
    }
    has_payload.then_some(item)
}

fn chip_button<F>(key: &'static str, label: &'static str, t: Theme, f: F) -> El
where
    F: Fn(&mut Launcher, &mut Tx) + 'static,
{
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .hit()
        .h(24.0)
        .px(8.0)
        .center()
        .radius(7.0)
        .fill(CLEAR)
        .border(1.0, t.border)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| f(s, tx))
        .child(text(label).font(sans(10.5, 550.0)).color(t.muted_text))
}

fn preview_meta_row(label: &'static str, value: String, t: &Theme) -> El {
    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(16.0)
        .py(2.0)
        .child(text(label).font(sans(11.5, 450.0)).color(t.faint))
        .child(
            text(value)
                .font(mono(11.5, 450.0))
                .color(t.muted_text)
                .truncate()
                .grow(1.0)
                .align(rune::Align::End)
                .max_w(260.0),
        )
}

fn clipboard_preview_pane(s: &Launcher, mode: &ClipboardMode, t: &Theme, scale: f32) -> El {
    let Some(preview) = mode.preview() else {
        return col()
            .key("clip-preview")
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(empty_state(
                "Select an entry",
                "Pick a clipboard entry to preview it.",
                t,
            ));
    };
    let mut content = col().w_full().grow(1.0).min_h(0.0).padding(16.0).gap(10.0);
    match preview.kind {
        ClipboardKind::Image => {
            content = content.child(match &preview.image {
                ImagePreview::Ready(pixels) => el()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .radius(CARD_RADIUS)
                    .clip_rounded(CARD_RADIUS)
                    .fill(t.surface)
                    .border(1.0, t.border)
                    .child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fit)),
                ImagePreview::Pending => {
                    empty_state("Loading image…", "Decoding the image preview.", t)
                }
                ImagePreview::Unavailable => {
                    empty_state("Image", "Preview unavailable for this image.", t)
                }
            });
        }
        ClipboardKind::Link => {
            let url_key = preview.url.clone().unwrap_or_else(|| {
                preview
                    .text
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            });
            content = content.child(link_preview_card(
                preview.link.as_ref(),
                s.local.link_pixels.get(&url_key),
                t,
                scale,
            ));
        }
        ClipboardKind::Files => {
            let mut files = col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .gap(6.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                });
            if preview.files.is_empty() {
                files = files.child(
                    text(preview.text.clone())
                        .font(mono(12.5, 450.0).lh(20.0))
                        .color(t.text)
                        .wrap(),
                );
            }
            for file in &preview.files {
                let mut card = col()
                    .w_full()
                    .px(10.0)
                    .py(8.0)
                    .gap(2.0)
                    .radius(ROW_RADIUS)
                    .fill(t.tile)
                    .border(1.0, t.border)
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .items_center()
                            .child(
                                row()
                                    .h(20.0)
                                    .px(6.0)
                                    .center()
                                    .radius(6.0)
                                    .fill(t.tile)
                                    .child(
                                        text(file.kind).font(mono(10.0, 550.0)).color(t.muted_text),
                                    ),
                            )
                            .child(
                                text(file.path.clone())
                                    .font(mono(11.5, 450.0))
                                    .color(t.text)
                                    .truncate()
                                    .grow(1.0),
                            ),
                    );
                if !file.exists {
                    card = card.child(
                        text("File is no longer available")
                            .font(sans(11.0, 500.0))
                            .color(t.danger),
                    );
                }
                files = files.child(card);
            }
            content = content.child(files);
        }
        ClipboardKind::Color => {
            let color = preview.color.unwrap_or(ansa_clipboard::RgbaColor {
                red: 0,
                green: 0,
                blue: 0,
                alpha: 255,
            });
            content = content.child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .center()
                    .gap(12.0)
                    .child(
                        el().size(160.0, 160.0)
                            .radius(18.0)
                            .fill(
                                Color::srgb_u8(color.red, color.green, color.blue)
                                    .alpha(color.alpha as f32 / 255.0),
                            )
                            .border(1.0, t.border_strong),
                    )
                    .child(text(color.hex()).font(mono(13.0, 500.0)).color(t.text))
                    .child(
                        text(preview.text.clone())
                            .font(mono(11.5, 450.0))
                            .color(t.muted_text),
                    ),
            );
        }
        _ => {
            let mut text_box = col()
                .key("clip-text")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(14.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border);
            text_box = text_box.child(
                text(preview.text.clone())
                    .font(mono(12.5, 450.0).lh(20.0))
                    .color(t.text)
                    .wrap(),
            );
            if preview.truncated {
                text_box = text_box.child(
                    text(format!(
                        "Preview truncated at {MAX_CLIPBOARD_PREVIEW_CHARS} characters"
                    ))
                    .font(mono(10.5, 500.0))
                    .color(t.faint),
                );
            }
            content = content.child(text_box);
        }
    }

    let now = mode.now();
    let mut info_rows = col().w_full().gap(1.0);
    if let Some(source) = preview.source.as_ref() {
        info_rows = info_rows.child(preview_meta_row("From", source.name().to_owned(), t));
    }
    info_rows = info_rows.child(preview_meta_row("Type", preview.kind.label().to_owned(), t));
    if preview.kind != ClipboardKind::Image {
        info_rows = info_rows.child(preview_meta_row(
            "Characters",
            preview.characters.to_string(),
            t,
        ));
        info_rows = info_rows.child(preview_meta_row("Words", preview.words.to_string(), t));
    }
    if let Some((width, height)) = preview.dimensions {
        info_rows = info_rows.child(preview_meta_row(
            "Dimensions",
            format!("{width} × {height}"),
            t,
        ));
    }
    if preview.copy_count > 1 {
        info_rows = info_rows.child(preview_meta_row(
            "Times copied",
            preview.copy_count.to_string(),
            t,
        ));
        info_rows = info_rows.child(preview_meta_row(
            "Last copied",
            crate::views::clipboard::copied_label(preview.last_copied_at, now),
            t,
        ));
    } else {
        info_rows = info_rows.child(preview_meta_row(
            "Copied",
            crate::views::clipboard::copied_label(preview.first_copied_at, now),
            t,
        ));
    }
    if preview.truncated {
        info_rows = info_rows.child(preview_meta_row(
            "Preview",
            format!("truncated at {MAX_CLIPBOARD_PREVIEW_CHARS} characters"),
            t,
        ));
    }
    if matches!(preview.kind, ClipboardKind::Image | ClipboardKind::Files)
        && (preview.kind == ClipboardKind::Image
            || preview.ocr_status != ansa_clipboard::OcrStatus::NotApplicable
            || preview.ocr_text.is_some()
            || preview.ocr_error.is_some())
    {
        let ocr_enabled = s.local.clipboard_settings.ocr_enabled;
        let status = match preview.ocr_status {
            ansa_clipboard::OcrStatus::NotApplicable => {
                if ocr_enabled {
                    "Not eligible"
                } else {
                    "Off"
                }
            }
            ansa_clipboard::OcrStatus::Pending if !ocr_enabled => "Paused",
            ansa_clipboard::OcrStatus::Pending => "Extracting text…",
            ansa_clipboard::OcrStatus::Ready => "Text ready",
            ansa_clipboard::OcrStatus::Failed => "Failed",
        };
        info_rows = info_rows.child(preview_meta_row("OCR", status.to_owned(), t));
        if let Some(error) = preview.ocr_error.as_ref() {
            info_rows = info_rows.child(preview_meta_row("OCR error", error.clone(), t));
        }
        if let Some(text) = preview.ocr_text.as_ref() {
            let mut line: String = text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(120)
                .collect();
            if text.chars().count() > 120 {
                line.push('…');
            }
            if !line.is_empty() {
                info_rows = info_rows.child(preview_meta_row("OCR text", line, t));
            }
        }
    }

    col()
        .key("clip-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .child(content)
        .child(
            col()
                .w_full()
                .padding(16.0)
                .gap(2.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
                .border_layout()
                .max_h(150.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(info_rows),
        )
}

fn link_preview_card(
    link: Option<&LinkPreview>,
    pixels: Option<&crate::features::LinkImagePixels>,
    t: &Theme,
    scale: f32,
) -> El {
    let banner = match link {
        Some(LinkPreview {
            status: LinkPreviewStatus::Ready,
            ..
        }) => {
            if let Some(image) = pixels.and_then(|pixels| pixels.image.as_ref()) {
                el().w_full()
                    .max_h(230.0)
                    .radius(CARD_RADIUS)
                    .clip_rounded(CARD_RADIUS)
                    .fill(t.surface)
                    .border(1.0, t.border)
                    .child(el().w_full().h_full().pixels_fit(image, SurfaceFit::Fit))
            } else {
                el().w_full()
                    .max_h(160.0)
                    .radius(CARD_RADIUS)
                    .fill(t.surface)
                    .border(1.0, t.border)
                    .center()
                    .child(glyph_tile(Icon::Link, 40.0, *t, false, scale))
            }
        }
        Some(LinkPreview {
            status: LinkPreviewStatus::Loading,
            ..
        }) => el()
            .w_full()
            .max_h(160.0)
            .radius(CARD_RADIUS)
            .fill(t.surface)
            .border(1.0, t.border)
            .center()
            .child(
                text("Loading preview…")
                    .font(sans(12.0, 450.0))
                    .color(t.muted_text),
            ),
        Some(LinkPreview {
            status: LinkPreviewStatus::Failed(_),
            ..
        })
        | None => el()
            .w_full()
            .max_h(160.0)
            .radius(CARD_RADIUS)
            .fill(t.surface)
            .border(1.0, t.border)
            .center()
            .child(glyph_tile(Icon::Link, 40.0, *t, false, scale)),
    };
    banner.grow(1.0).min_h(0.0)
}

fn keyword_chip(keyword: &str, t: &Theme) -> El {
    row()
        .h(28.0)
        .px(8.0)
        .center()
        .radius(CHIP_RADIUS)
        .fill(t.selection)
        .border(1.0, t.border)
        .child(
            text(format!("{{{keyword}}}"))
                .font(mono(10.5, 550.0))
                .color(t.text),
        )
}

fn tag_chip(tag: &str, t: &Theme) -> El {
    row()
        .h(22.0)
        .px(7.0)
        .center()
        .radius(CHIP_RADIUS)
        .fill(t.tile)
        .border(1.0, t.border)
        .child(
            text(tag.to_owned())
                .font(mono(10.5, 500.0))
                .color(t.muted_text),
        )
}

fn placeholder_spans(body: &str, t: &Theme) -> Vec<rune::Span> {
    let mut spans = Vec::new();
    let bytes = body.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'{'
            && let Some(offset) = body[index + 1..].find('}')
        {
            let end = index + 1 + offset + 1;
            if end <= body.len() {
                spans.push(
                    rune::Span::new(index, end)
                        .weight(600.0)
                        .color(t.text)
                        .bg(t.selection, 2.0),
                );
                index = end;
                continue;
            }
        }
        index += 1;
    }
    spans
}

fn snippets_surface(s: &Launcher, mode: &SnippetMode, t: &Theme, scale: f32) -> El {
    let mut rows = Vec::new();
    let mut toolbar = row().w_full().h(30.0).px(10.0).items_center().gap(6.0);
    toolbar = toolbar
        .child(
            text(mode.status().to_owned())
                .font(mono(10.5, 450.0))
                .color(t.muted_text)
                .truncate()
                .grow(1.0),
        )
        .child(chip_button("snippet-new", "New", *t, |s, tx| {
            s.form_begin_new(true);
            tx.focus("form-field-0", false);
        }));
    rows.push(toolbar);
    for (index, row_data) in mode.rows().iter().enumerate() {
        let selected = mode.selected() == index;
        let leading = el().w(78.0).center().child(
            row_data
                .keyword
                .as_ref()
                .map(|keyword| keyword_chip(keyword, t))
                .unwrap_or_else(|| glyph_tile(Icon::Doc, 28.0, *t, selected, scale)),
        );
        let subtitle = row_data.preview.replace('\n', " ");
        let mut item = row()
            .key(format!("snippet-row-{index}"))
            .role("button")
            .label(row_data.name.clone())
            .focusable(true)
            .hit()
            .w_full()
            .h(48.0)
            .px(10.0)
            .gap(11.0)
            .items_center()
            .radius(ROW_RADIUS)
            .fill(selection_fill(*t, s.glass, selected))
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                s.select_feature_row(index);
                tx.focus("feature-search", false);
                s.activate_snippets(tx);
            })
            .child(leading)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .justify_center()
                    .child(
                        text(row_data.name.clone())
                            .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                            .color(t.text)
                            .truncate(),
                    )
                    .child(
                        text(subtitle)
                            .font(sans(11.0, 450.0))
                            .color(t.faint)
                            .truncate(),
                    ),
            );
        if let Some(tag) = row_data.tags.first() {
            item = item.child(tag_chip(tag, t));
        }
        rows.push(item);
    }
    if mode.rows().is_empty() {
        rows.push(empty_state_with_icon(
            Icon::Documents,
            "No snippets yet",
            "Create a snippet to expand saved text with placeholders.",
            t,
        ));
    }
    let mut pane = col()
        .key("snippet-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .pb(FLOATING_FOOTER_CLEARANCE);
    if let Some(row_data) = mode.selected_row() {
        let expanded = ansa_snippets::expand_placeholders(
            &row_data.body,
            &ansa_snippets::PlaceholderContext::new(crate::features::unix_now()),
        );
        let body_text = match expanded {
            Ok(text) => text,
            Err(error) => format!("Placeholder error: {error}\n\n{}", row_data.body),
        };
        let spans = placeholder_spans(&row_data.body, t);
        let lines = row_data.body.split('\n').count();
        let characters = row_data.body.chars().count();
        let mut meta = col().w_full().gap(2.0);
        meta = meta.child(preview_meta_row(
            "Expands when you type",
            row_data.keyword.clone().unwrap_or_else(|| "—".to_owned()),
            t,
        ));
        meta = meta.child(preview_meta_row(
            "Content",
            format!("{lines} line(s) · {characters} characters"),
            t,
        ));
        if !row_data.tags.is_empty() {
            let mut tags = row().gap(5.0).flex_wrap();
            for tag in &row_data.tags {
                tags = tags.child(tag_chip(tag, t));
            }
            meta = meta.child(
                row()
                    .w_full()
                    .justify_between()
                    .gap(16.0)
                    .items_center()
                    .py(2.0)
                    .child(text("Tags").font(sans(11.5, 450.0)).color(t.faint))
                    .child(tags),
            );
        }
        let mut body_box = text(body_text)
            .font(mono(12.5, 450.0).lh(20.0))
            .color(t.text)
            .wrap();
        if !spans.is_empty() {
            body_box = body_box.spans(spans);
        }
        pane = pane
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .padding(20.0)
                    .gap(12.0)
                    .child(
                        text(row_data.name.clone())
                            .font(sans(18.0, 650.0))
                            .color(t.text)
                            .truncate(),
                    )
                    .child(
                        col()
                            .w_full()
                            .grow(1.0)
                            .min_h(0.0)
                            .scroll(ScrollSpec {
                                stick_bottom: false,
                            })
                            .padding(14.0)
                            .radius(CARD_RADIUS)
                            .fill(t.surface)
                            .border(1.0, t.border)
                            .child(body_box),
                    ),
            )
            .child(
                col()
                    .w_full()
                    .padding(16.0)
                    .gap(2.0)
                    .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
                    .border_layout()
                    .child(meta),
            )
    } else {
        pane = pane.child(empty_state(
            "Select a snippet",
            "Pick a snippet to preview and insert it.",
            t,
        ));
    }
    split_layout(list_shell(rows), pane, t)
}

fn scripts_surface(s: &Launcher, mode: &ScriptsMode, t: &Theme, scale: f32) -> El {
    let mut rows = Vec::new();
    let mut toolbar = row().w_full().h(30.0).px(4.0).items_center().gap(6.0);
    toolbar = toolbar
        .child(
            text(mode.status().to_owned())
                .font(mono(10.5, 450.0))
                .color(t.muted_text)
                .truncate()
                .grow(1.0),
        )
        .child(chip_button("script-new", "New", *t, |s, tx| {
            s.form_begin_new(false);
            if s.local.form.is_some() {
                let focus = s.local.form.as_ref().map_or(0, |form| form.focus);
                tx.focus(format!("form-field-{focus}"), false);
            }
        }));
    rows.push(toolbar);
    let selected_id = mode.selected_row().map(|row| row.id.clone());
    for (index, row_data) in mode.visible_rows().enumerate() {
        let selected = selected_id.as_deref() == Some(row_data.id.as_str());
        let subtitle = row_data
            .description
            .lines()
            .next()
            .filter(|line| !line.is_empty())
            .unwrap_or(&row_data.program)
            .to_owned();
        let mut item = row()
            .key(format!("script-row-{index}"))
            .role("button")
            .label(row_data.name.clone())
            .focusable(true)
            .hit()
            .w_full()
            .h(48.0)
            .px(10.0)
            .gap(11.0)
            .items_center()
            .radius(ROW_RADIUS)
            .fill(selection_fill(*t, s.glass, selected))
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut Launcher, _tx: &mut Tx| s.select_feature_row(index))
            .child(glyph_tile(Icon::Code, 28.0, *t, selected, scale))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .justify_center()
                    .child(
                        text(row_data.name.clone())
                            .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                            .color(t.text)
                            .truncate(),
                    )
                    .child(
                        text(subtitle)
                            .font(sans(11.0, 450.0))
                            .color(t.faint)
                            .truncate(),
                    ),
            );
        if row_data.running {
            item = item.child(
                row()
                    .h(22.0)
                    .px(8.0)
                    .center()
                    .radius(CHIP_RADIUS)
                    .fill(t.selection)
                    .border(1.0, t.border)
                    .child(text("Running").font(mono(10.0, 550.0)).color(t.text)),
            );
        } else if let Some(keyword) = row_data.keyword.as_ref() {
            item = item.child(keyword_chip(keyword, t));
        }
        rows.push(item);
    }
    if mode.rows().is_empty() {
        rows.push(empty_state_with_icon(
            Icon::Code,
            "No script commands yet",
            "Register a program and arguments as a searchable command.",
            t,
        ));
    }
    let mut pane = col()
        .key("script-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .pb(FLOATING_FOOTER_CLEARANCE);
    if let Some(row_data) = mode.selected_row() {
        let running = mode.is_running() && row_data.running;
        let status = if running {
            "Running".to_owned()
        } else if mode.is_running() {
            "Another script is running".to_owned()
        } else if !mode.console().is_empty() && row_data.running {
            "Finished".to_owned()
        } else {
            "Ready to run".to_owned()
        };
        let header = row()
            .w_full()
            .items_center()
            .gap(10.0)
            .padding(16.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
            .border_layout()
            .child(
                text(row_data.program.clone())
                    .font(mono(12.0, 450.0))
                    .color(t.muted_text)
                    .truncate()
                    .grow(1.0),
            )
            .child(
                row()
                    .h(22.0)
                    .px(8.0)
                    .center()
                    .radius(CHIP_RADIUS)
                    .fill(t.selection)
                    .border(1.0, t.border)
                    .child(text(status).font(mono(10.0, 550.0)).color(t.text)),
            );
        let mut details = col()
            .w_full()
            .padding(20.0)
            .gap(10.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
            .border_layout();
        if !row_data.description.trim().is_empty() {
            details = details.child(
                text(row_data.description.clone())
                    .font(sans(12.5, 450.0).lh(19.0))
                    .color(t.muted_text)
                    .wrap(),
            );
        }
        let command = std::iter::once(row_data.program.clone())
            .chain(row_data.args.iter().cloned())
            .collect::<Vec<_>>();
        let mut command_box = col()
            .w_full()
            .padding(12.0)
            .gap(2.0)
            .radius(CARD_RADIUS)
            .fill(t.surface)
            .border(1.0, t.border)
            .child(
                text(quote_arguments(&command))
                    .font(mono(12.0, 450.0).lh(19.0))
                    .color(t.text)
                    .wrap(),
            );
        if let Some(cwd) = row_data.cwd.as_ref() {
            command_box = command_box.child(
                text(format!("# Working directory: {cwd}"))
                    .font(mono(11.5, 450.0).lh(18.0))
                    .color(t.faint)
                    .wrap(),
            );
        }
        if let Some(keyword) = row_data.keyword.as_ref() {
            command_box = command_box.child(
                text(format!("# Keyword: {keyword}"))
                    .font(mono(11.5, 450.0).lh(18.0))
                    .color(t.faint),
            );
        }
        details = details.child(command_box);
        let mut console = col()
            .key("script-console")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec { stick_bottom: true })
            .padding(14.0)
            .gap(2.0)
            .fill(t.surface);
        if mode.console().is_empty() {
            console = console.child(
                text("No output to display.")
                    .font(mono(11.5, 450.0))
                    .color(t.faint),
            );
        }
        for line in mode.console() {
            let color = match line.stream {
                ConsoleStream::Stdout => t.text,
                ConsoleStream::Stderr => t.danger,
                ConsoleStream::Info => t.faint,
                ConsoleStream::Error => t.danger,
            };
            console = console.child(
                text(line.text.clone())
                    .font(mono(11.5, 450.0).lh(19.0))
                    .color(color)
                    .wrap(),
            );
        }
        pane = pane
            .child(header)
            .child(details)
            .child(
                row()
                    .w_full()
                    .padding(16.0)
                    .items_center()
                    .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
                    .border_layout()
                    .child(
                        text("Output")
                            .font(sans(11.5, 550.0))
                            .color(t.faint)
                            .grow(1.0),
                    )
                    .child(
                        text(if running { "Live output" } else { "Last run" })
                            .font(mono(10.0, 450.0))
                            .color(t.faint),
                    ),
            )
            .child(console);
    } else {
        pane = pane.child(empty_state(
            "Select a script",
            "Pick a script to run or inspect its output.",
            t,
        ));
    }
    split_layout(list_shell(rows), pane, t)
}

fn window_editor_view(
    s: &Launcher,
    editor: &crate::window_editor::WindowEditor,
    t: &Theme,
    scale: f32,
) -> El {
    use crate::window_editor::{EditorKind, parse_display, parse_preset, parse_region};

    let mut preview = col()
        .key("window-editor-preview")
        .w(232.0)
        .h_full()
        .min_h(0.0)
        .padding(16.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(10.0)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .border_layout();
    let deleting = editor.deleting();
    match &editor.kind {
        EditorKind::Settings => {
            preview = preview
                .child(glyph_tile(Icon::Settings, 42.0, *t, false, scale))
                .child(text("Window Management").font(sans(14.0, 600.0)).color(t.text))
                .child(
                    text("Gaps apply to layout commands. Native maximize keeps the system placement.")
                        .font(sans(11.5, 450.0).lh(17.0))
                        .color(t.muted_text)
                        .wrap(),
                )
                .child(spacer())
                .child(ghost_button(
                    "window-reset-defaults",
                    "Reset defaults",
                    *t,
                    |s, _tx| s.window_reset_defaults(),
                ));
        }
        EditorKind::Command(id) => {
            if let Some(region) = s.window_command_preview(id).and_then(|op| op.preview()) {
                preview = preview.child(window_layout_preview(region, 190.0, t));
            } else {
                preview = preview.child(glyph_tile(Icon::WindowLayout, 42.0, *t, false, scale));
            }
            preview = preview
                .child(
                    text("Command preferences")
                        .font(sans(13.5, 600.0))
                        .color(t.text),
                )
                .child(
                    text("Rename the search alias, assign a global shortcut, or disable this command.")
                        .font(sans(11.5, 450.0).lh(17.0))
                        .color(t.muted_text)
                        .wrap(),
                );
        }
        EditorKind::Preset(id) => {
            let _ = id;
            let geometry = parse_preset(editor.value(3).trim(), editor.value(4).trim()).ok();
            let work = parse_display(editor.value(5))
                .ok()
                .flatten()
                .unwrap_or_else(|| ansa_platform_api::window::WorkArea::new(0, 0, 1920, 1080));
            let gaps = if editor.toggles.get(1).is_some_and(|(_, on)| *on) {
                s.window.settings.gaps()
            } else {
                ansa_platform_api::window::management::Gaps::default()
            };
            if let Some(geometry) = geometry {
                let region = ansa_platform_api::window::management::Region::capture(
                    geometry.bounds(work, gaps),
                    work,
                );
                preview = preview.child(window_layout_preview(region, 190.0, t));
            }
            preview = preview
                .child(
                    text(format!("Work area · {} × {}", work.width, work.height))
                        .font(mono(10.5, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                )
                .child(
                    text("Percent geometry is relative to the anchored region; px geometry accepts a fixed rectangle.")
                        .font(sans(11.5, 450.0).lh(17.0))
                        .color(t.muted_text)
                        .wrap(),
                );
        }
        EditorKind::Layout(_, entries) => {
            let mut list = col().w_full().gap(2.0);
            for (index, entry) in entries.iter().enumerate() {
                let selected = index == editor.selected;
                let label = if entry.title.is_empty() {
                    entry.app.clone()
                } else {
                    entry.title.clone()
                };
                let region = if index == editor.selected {
                    parse_region(editor.value(4).trim()).ok().or_else(|| {
                        ansa_platform_api::window::management::Region::from_edges(entry.edges)
                    })
                } else {
                    ansa_platform_api::window::management::Region::from_edges(entry.edges)
                };
                let tile = region.map_or_else(
                    || glyph_tile(Icon::Windows, 24.0, *t, selected, scale),
                    |region| layout_region_tile(region, 24.0, t),
                );
                list = list.child(
                    row()
                        .key(format!("layout-entry-{index}"))
                        .role("button")
                        .label(label.clone())
                        .focusable(true)
                        .hit()
                        .w_full()
                        .h(32.0)
                        .px(6.0)
                        .gap(7.0)
                        .items_center()
                        .radius(CHIP_RADIUS)
                        .fill(if selected { t.selected(s.glass) } else { CLEAR })
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                            s.window_select_layout_row(index, tx)
                        })
                        .child(tile)
                        .child(
                            text(label)
                                .font(sans(11.5, 500.0))
                                .color(t.text)
                                .truncate()
                                .grow(1.0),
                        ),
                );
            }
            if entries.is_empty() {
                list = list.child(
                    text("No windows in this layout yet.")
                        .font(sans(11.5, 450.0))
                        .color(t.muted_text)
                        .wrap(),
                );
            }
            let mut controls = row().w_full().gap(6.0).flex_wrap();
            controls = controls.child(ghost_button(
                "layout-add-windows",
                "Add open windows",
                *t,
                |s, _tx| s.window_add_layout_windows(),
            ));
            if !entries.is_empty() {
                controls = controls.child(ghost_button(
                    "layout-remove-window",
                    "Remove selected",
                    *t,
                    |s, tx| s.window_remove_layout_row(tx),
                ));
            }
            preview = preview
                .child(text("Windows").font(sans(12.5, 600.0)).color(t.text))
                .child(
                    el().w_full()
                        .grow(1.0)
                        .min_h(0.0)
                        .scroll(ScrollSpec {
                            stick_bottom: false,
                        })
                        .child(list),
                )
                .child(controls);
        }
        #[cfg(windows)]
        EditorKind::Exact(_, resize, _) => {
            preview = preview
                .child(glyph_tile(
                    if *resize {
                        Icon::WindowMaximize
                    } else {
                        Icon::WindowMove
                    },
                    42.0,
                    *t,
                    false,
                    scale,
                ))
                .child(
                    text(if *resize {
                        "Resize Window"
                    } else {
                        "Move Window"
                    })
                    .font(sans(14.0, 600.0))
                    .color(t.text),
                )
                .child(
                    text(if *resize {
                        "Enter the visible width and height. Apps can enforce a minimum size."
                    } else {
                        "Offsets are relative to the display work area. Window size is preserved."
                    })
                    .font(sans(11.5, 450.0).lh(17.0))
                    .color(t.muted_text)
                    .wrap(),
                );
        }
        #[cfg(windows)]
        EditorKind::Grid(_, _, _) => {
            let active = parse_region(editor.value(0).trim())
                .ok()
                .map(|region| region.edges());
            let mut grid = col().gap(4.0);
            for y in 0..4u8 {
                let mut line = row().gap(4.0);
                for x in 0..6u8 {
                    let selected = active.is_some_and(|[l, top, r, b]| {
                        x * 20 >= l && (x + 1) * 20 <= r && y * 30 >= top && (y + 1) * 30 <= b
                    });
                    line = line.child(
                        el().key(format!("window-grid-{x}-{y}"))
                            .role("button")
                            .label(format!("Grid row {}, column {}", y + 1, x + 1))
                            .focusable(true)
                            .hit()
                            .size(22.0, 22.0)
                            .radius(5.0)
                            .fill(if selected {
                                t.text.alpha(0.55)
                            } else {
                                t.surface
                            })
                            .border(1.0, t.border)
                            .hover(t.hover)
                            .cursor(Cursor::Pointer)
                            .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                                s.window_select_grid_cell([x, y], tx)
                            }),
                    );
                }
                grid = grid.child(line);
            }
            preview = preview
                .child(text("Window Grid").font(sans(14.0, 600.0)).color(t.text))
                .child(grid)
                .child(
                    text("Click two corners to mark a region, or use arrows while recording.")
                        .font(sans(11.5, 450.0).lh(17.0))
                        .color(t.muted_text)
                        .wrap(),
                );
        }
    }

    let mut fields = col().w_full().gap(10.0);
    let hotkey_field = editor.hotkey_field();
    for (index, (label, field)) in editor.fields.iter().enumerate() {
        let mut input = text_input(field, sans(13.0, 450.0).lh(19.0))
            .key(format!("window-field-{index}"))
            .label((*label).to_owned())
            .single_line()
            .w_full()
            .h(38.0)
            .px(10.0)
            .py(9.0)
            .radius(CONTROL_RADIUS)
            .fill(t.field)
            .border(1.0, t.border)
            .color(t.text)
            .placeholder(*label, t.muted_text)
            .on_edit(move |s: &mut Launcher| {
                &mut s
                    .window
                    .editor
                    .as_mut()
                    .expect("window editor mounted")
                    .fields[index]
                    .1
            })
            .on_input_change(move |s: &mut Launcher, _tx: &mut Tx| {
                s.window.window_field_focus = index;
                if let Some(editor) = s.window.editor.as_mut() {
                    editor.error = None;
                }
            });
        if hotkey_field == Some(index) {
            input = input.read_only(true);
        }
        let mut row_el = row()
            .key(format!("window-field-row-{index}"))
            .w_full()
            .gap(8.0)
            .items_center()
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(
                        text((*label).to_owned())
                            .font(sans(11.5, 500.0))
                            .color(t.muted_text),
                    )
                    .child(input),
            );
        if hotkey_field == Some(index) {
            row_el = row_el
                .child(
                    el().key(format!("window-record-{index}"))
                        .role("button")
                        .label("Record shortcut")
                        .focusable(true)
                        .hit()
                        .h(34.0)
                        .px(10.0)
                        .center()
                        .radius(CONTROL_RADIUS)
                        .fill(if editor.recording {
                            t.selected(s.glass)
                        } else {
                            t.tile
                        })
                        .border(1.0, t.border)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                            if let Some(editor) = s.window.editor.as_mut() {
                                editor.recording = !editor.recording;
                            }
                            s.window.window_field_focus = index;
                            tx.focus(format!("window-field-{index}"), false);
                        })
                        .child(
                            text(
                                if editor.recording {
                                    "Press keys…"
                                } else {
                                    "Record"
                                }
                                .to_owned(),
                            )
                            .font(sans(11.5, 550.0))
                            .color(t.text),
                        ),
                )
                .child(ghost_button(
                    "window-clear-hotkey",
                    "Clear",
                    *t,
                    move |s, _tx| s.window_set_field(index, String::new()),
                ));
        }
        fields = fields.child(row_el);
    }
    for (index, (label, on)) in editor.toggles.iter().enumerate() {
        fields = fields.child(window_toggle_row(
            format!("window-toggle-{index}"),
            &format!("{label} · {}+{}", platform_ui::alt_modifier(), index + 1),
            *on,
            t,
            move |s, _tx| s.window_toggle(index),
        ));
    }

    let error_el = editor.error.as_ref().map(|error| {
        row()
            .w_full()
            .px(10.0)
            .py(8.0)
            .radius(CHIP_RADIUS)
            .fill(t.danger.alpha(0.12))
            .border(1.0, t.danger.alpha(0.4))
            .child(
                text(error.clone())
                    .font(sans(12.0, 500.0))
                    .color(t.danger)
                    .wrap(),
            )
    });

    let mut footer = row().w_full().gap(8.0).items_center();
    if deleting {
        footer = footer.child(ghost_button(
            "window-editor-delete",
            "Delete",
            *t,
            |s, tx| s.delete_window_definition(tx),
        ));
    }
    footer = footer
        .child(spacer())
        .child(ghost_button(
            "window-editor-cancel",
            "Cancel",
            *t,
            |s, tx| s.close_window_editor(tx),
        ))
        .child(action_button(
            "window-editor-save",
            editor.primary(),
            *t,
            true,
            |s, tx| {
                s.save_window_editor(tx);
            },
        ));

    let form_area = col()
        .key("window-editor-fields")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .padding(16.0)
        .gap(10.0)
        .child(fields);
    let mut right = col()
        .key("window-editor-form")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .child(form_area);
    if let Some(error_el) = error_el {
        right = right.child(el().w_full().padding(16.0).child(error_el));
    }
    right = right.child(
        el().w_full()
            .padding(12.0)
            .pb(FLOATING_FOOTER_CLEARANCE)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
            .border_layout()
            .child(footer),
    );

    col()
        .key("window-editor")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(
            row()
                .w_full()
                .h(38.0)
                .px(16.0)
                .items_center()
                .gap(8.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
                .border_layout()
                .child(
                    text(editor.title.clone())
                        .font(sans(13.0, 600.0))
                        .color(t.text)
                        .truncate()
                        .grow(1.0),
                )
                .child(
                    text(format!(
                        "{} S save · Esc close",
                        platform_ui::primary_modifier()
                    ))
                    .font(mono(10.0, 450.0))
                    .color(t.faint),
                ),
        )
        .child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(preview)
                .child(right),
        )
}

fn windows_surface(
    s: &Launcher,
    mode: &crate::views::windows::WindowMode,
    t: &Theme,
    scale: f32,
) -> El {
    let mut rows = Vec::new();
    let mut family = String::new();
    let selected_id = mode.selected().map(|row| row.id);
    for (index, row_data) in mode.rows().iter().enumerate() {
        let selected = selected_id == Some(row_data.id);
        let group = if row_data.frequent && mode.query().is_empty() {
            "Frequently Used".to_owned()
        } else {
            row_data.display.clone()
        };
        if mode.catalog && group != family {
            rows.push(
                row()
                    .key(format!("window-group-{group}-{index}"))
                    .w_full()
                    .h(28.0)
                    .px(10.0)
                    .items_center()
                    .child(text(group.clone()).font(sans(11.5, 550.0)).color(t.faint)),
            );
            family = group;
        }
        let artwork =
            if let Some(region) = row_data.operation.and_then(|operation| operation.preview()) {
                layout_region_tile(region, 28.0, t)
            } else {
                native_artwork(
                    s,
                    row_data.icon_source.as_deref(),
                    if row_data.command_id.is_some() {
                        Icon::WindowLayout
                    } else {
                        Icon::Windows
                    },
                    28.0,
                    *t,
                    selected,
                    scale,
                )
            };
        let subtitle = if row_data.focused {
            format!("{} · Previous window", row_data.app)
        } else if !row_data.state.is_empty() && row_data.state != "normal" {
            format!("{} · {}", row_data.app, row_data.state)
        } else {
            row_data.app.clone()
        };
        let trailing = if mode.catalog {
            row_data.shortcut.clone()
        } else {
            row_data.display.clone()
        };
        let id = row_data.id;
        let mut item = row()
            .key(format!("window-row-{id}-{index}"))
            .role("button")
            .label(row_data.title.clone())
            .focusable(true)
            .hit()
            .w_full()
            .h(50.0)
            .px(10.0)
            .gap(11.0)
            .items_center()
            .radius(ROW_RADIUS)
            .fill(selection_fill(*t, s.glass, selected))
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut Launcher, _tx: &mut Tx| s.select_feature_row(index))
            .child(artwork)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(1.0)
                    .justify_center()
                    .child(
                        text(row_data.title.clone())
                            .font(sans(13.5, if selected { 600.0 } else { 500.0 }))
                            .color(t.text)
                            .truncate(),
                    )
                    .child(
                        text(subtitle)
                            .font(sans(11.0, 450.0))
                            .color(t.faint)
                            .truncate(),
                    ),
            );
        if !trailing.is_empty() {
            item = item.child(text(trailing).font(mono(10.0, 450.0)).color(t.faint));
        }
        rows.push(item);
    }
    if mode.rows().is_empty() {
        let message = if mode.query().is_empty() {
            mode.status().to_owned()
        } else {
            "No matching windows or layouts".to_owned()
        };
        rows.push(empty_state_with_icon(
            Icon::WindowLayout,
            "Window management",
            &message,
            t,
        ));
    }

    let tab = |key: &'static str, label: &'static str, active: bool, query: &'static str| {
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .hit()
            .h(28.0)
            .px(10.0)
            .center()
            .radius(CHIP_RADIUS)
            .fill(if active { t.selected(s.glass) } else { CLEAR })
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                s.query = rune::TextEdit::new(query);
                s.on_query_changed(tx);
            })
            .child(
                text(label)
                    .font(sans(12.5, if active { 600.0 } else { 500.0 }))
                    .color(if active { t.text } else { t.muted_text }),
            )
    };
    let mut left = col().key("windows-list").w_full().h_full().min_h(0.0);
    left = left.child(
        row()
            .w_full()
            .h(40.0)
            .px(12.0)
            .gap(4.0)
            .items_center()
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
            .border_layout()
            .child(tab(
                "windows-tab-windows",
                "Windows",
                !mode.catalog,
                "windows ",
            ))
            .child(tab(
                "windows-tab-layouts",
                "Layouts",
                mode.catalog,
                "window management ",
            ))
            .child(spacer())
            .child(
                text(mode.status().to_owned())
                    .font(mono(10.0, 450.0))
                    .color(t.faint)
                    .truncate()
                    .max_w(150.0),
            ),
    );
    left = left.child(el().w_full().grow(1.0).min_h(0.0).child(list_shell(rows)));

    let selected = mode.selected().cloned();
    let mut pane = col()
        .key("window-preview")
        .w_full()
        .h_full()
        .min_h(0.0)
        .padding(18.0)
        .pb(FLOATING_FOOTER_CLEARANCE)
        .gap(10.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        });
    if let Some(row_data) = selected {
        let shortcut = row_data.shortcut.clone();
        let mut heading = row().w_full().gap(10.0).items_baseline().child(
            text(row_data.title.clone())
                .font(sans(18.0, 650.0))
                .color(t.text)
                .truncate()
                .grow(1.0),
        );
        if !shortcut.is_empty() {
            let mut keys = row().gap(3.0).items_center();
            for part in shortcut.split_whitespace() {
                keys = keys.child(keycap(part, *t));
            }
            heading = heading.child(keys);
        }
        let subtitle = if mode.catalog {
            format!("{} · {}", row_data.app, row_data.display)
        } else if row_data.focused {
            format!("{} · {}", row_data.app, "Previous window")
        } else if row_data.state.is_empty() {
            row_data.app.clone()
        } else {
            format!("{} · {}", row_data.app, row_data.state)
        };
        pane = pane.child(heading).child(
            text(subtitle)
                .font(mono(11.0, 450.0))
                .color(t.muted_text)
                .truncate(),
        );
        let special = row_data.command_id.as_deref().unwrap_or_default();
        let layout = s.window.settings.layouts.get(special).cloned();
        let region = row_data
            .operation
            .and_then(|operation| operation.preview())
            .or_else(|| {
                layout.as_ref().and_then(|layout| {
                    layout.windows.first().and_then(|entry| {
                        ansa_platform_api::window::management::Region::from_edges(entry.edges)
                    })
                })
            });
        if let Some(region) = region {
            pane = pane.child(
                row()
                    .w_full()
                    .justify_center()
                    .child(window_layout_preview(region, 330.0, t)),
            );
        } else {
            pane = pane.child(
                row()
                    .w_full()
                    .gap(12.0)
                    .items_center()
                    .child(glyph_tile(
                        if row_data.command_id.is_some() {
                            Icon::WindowLayout
                        } else {
                            Icon::Windows
                        },
                        48.0,
                        *t,
                        false,
                        scale,
                    ))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(row_data.app.clone())
                                    .font(sans(14.0, 550.0))
                                    .color(t.text)
                                    .truncate(),
                            )
                            .child(
                                text(if row_data.state.is_empty() {
                                    "Window command"
                                } else {
                                    row_data.state
                                })
                                .font(mono(11.0, 450.0))
                                .color(t.faint),
                            ),
                    ),
            );
        }
        let mut info = col().w_full().gap(1.0);
        info = info.child(preview_meta_row(
            "Type",
            if row_data.command_id.is_some() {
                if layout.is_some() {
                    "Saved layout"
                } else {
                    "Window command"
                }
            } else {
                "Application window"
            }
            .to_owned(),
            t,
        ));
        if let Some(layout) = layout.as_ref() {
            info = info.child(preview_meta_row(
                "Windows",
                layout.windows.len().to_string(),
                t,
            ));
        }
        if !row_data.state.is_empty() {
            info = info.child(preview_meta_row("State", row_data.state.to_owned(), t));
        }
        info = info.child(preview_meta_row("Display", row_data.display.clone(), t));
        if !row_data.shortcut.is_empty() {
            info = info.child(preview_meta_row("Shortcut", row_data.shortcut.clone(), t));
        }
        pane = pane.child(
            col()
                .w_full()
                .padding(16.0)
                .gap(2.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(info),
        );
    } else {
        pane = pane.child(empty_state(
            "Select a window or layout",
            "Use the list to preview a window or arrangement.",
            t,
        ));
    }
    split_layout(left, pane, t)
}

fn form_view(s: &Launcher, t: &Theme) -> El {
    let Some(form) = s.local.form.as_ref() else {
        return el();
    };
    let mut pane = col()
        .key("form")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(24.0)
        .gap(12.0);
    if let Some(error) = &form.error {
        pane = pane.child(
            row()
                .w_full()
                .px(10.0)
                .py(8.0)
                .radius(CHIP_RADIUS)
                .fill(t.danger.alpha(0.12))
                .border(1.0, t.danger.alpha(0.4))
                .child(
                    text(error.clone())
                        .font(sans(12.0, 500.0))
                        .color(t.danger)
                        .wrap(),
                ),
        );
    }
    let labels = form.field_labels();
    let placeholders = form.placeholders();
    let mut fields = col()
        .w_full()
        .max_w(640.0)
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .gap(12.0);
    let order: &[usize] = if form.is_snippet() {
        &[0, 3, 1, 2]
    } else {
        &[0, 5, 2, 3, 4, 1]
    };
    for index in order.iter().copied().take(form.field_count()) {
        let label = labels.get(index).copied().unwrap_or("");
        let placeholder = placeholders.get(index).copied().unwrap_or("");
        let multiline = form.visible_lines(index) > 1;
        let focused = form.focus == index && form.field_count() > 0;
        let field_key = format!("form-field-{index}");
        let mut input = text_input(&form.fields[index], sans(13.0, 450.0).lh(19.0))
            .key(field_key)
            .label(label.to_owned())
            .grow(1.0)
            .min_h(if multiline {
                19.0 * form.visible_lines(index) as f32 + 18.0
            } else {
                38.0
            })
            .px(10.0)
            .py(9.0)
            .radius(CONTROL_RADIUS)
            .fill(t.field)
            .border(1.0, t.border)
            .color(t.text)
            .placeholder(placeholder, t.muted_text)
            .on_edit(move |s: &mut Launcher| {
                &mut s.local.form.as_mut().expect("form mounted").fields[index]
            })
            .on_input_change(move |s: &mut Launcher, _tx: &mut Tx| {
                if let Some(form) = s.local.form.as_mut() {
                    form.focus = index;
                    form.error = None;
                    form.error_field = None;
                }
            });
        if multiline {
            input = input.return_inserts_newline(index == 3 && form.is_snippet());
        } else {
            input = input.single_line();
        }
        let field = row()
            .key(format!("form-row-{index}"))
            .w_full()
            .h_fit()
            .items_start()
            .gap(12.0)
            .child(
                text(label.to_owned())
                    .font(sans(11.5, 500.0))
                    .color(if focused { t.text } else { t.muted_text })
                    .pt(10.0)
                    .w(116.0)
                    .align(rune::Align::End),
            )
            .child(col().grow(1.0).min_w(0.0).child(input));
        fields = fields.child(field);
        if index == 3 && form.is_snippet() {
            fields = fields.child(
                row()
                    .w_full()
                    .pl(128.0)
                    .child(
                        text(
                            "Include {Dynamic Placeholders} for context like the copied text or the current date.",
                        )
                        .font(sans(11.0, 450.0).lh(16.0))
                        .color(t.muted_text)
                        .wrap()
                        .grow(1.0),
                    ),
            );
            let mut picker = row().w_full().gap(5.0).flex_wrap().pl(128.0);
            for token in ["{date}", "{time}", "{datetime}", "{clipboard}", "{uuid}"] {
                picker = picker.child(chip_button("form-placeholder", token, *t, move |s, _tx| {
                    if let Some(form) = s.local.form.as_mut()
                        && let Some(body) = form.fields.get_mut(3)
                    {
                        body.insert(token);
                    }
                }));
            }
            fields = fields.child(picker);
        }
    }
    pane = pane.child(
        row()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .justify_center()
            .child(fields),
    );
    let save_label = if form.is_snippet() {
        "Save Snippet"
    } else {
        "Save Script"
    };
    let breadcrumb_glyph = if form.is_snippet() {
        Icon::Documents
    } else {
        Icon::Code
    };
    pane = pane.child(
        row()
            .w_full()
            .h(theme::FORM_FOOTER_HEIGHT)
            .items_center()
            .gap(8.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
            .border_layout()
            .child(
                row()
                    .gap(7.0)
                    .items_center()
                    .grow(1.0)
                    .child(icon(breadcrumb_glyph.rune(), 15.0).color(t.muted_text))
                    .child(
                        text(form.title().to_owned())
                            .font(sans(12.0, 550.0))
                            .color(t.text),
                    ),
            )
            .child(
                text(format!(
                    "Esc cancels · {} saves · click Save or press {}",
                    platform_ui::shortcut_label("Ctrl+S"),
                    platform_ui::enter_key()
                ))
                .font(mono(10.0, 450.0))
                .color(t.faint),
            )
            .child(ghost_button("form-cancel", "Cancel", *t, |s, tx| {
                s.close_form();
                tx.focus("search", false);
            }))
            .child(
                row()
                    .key("form-save")
                    .role("button")
                    .label(save_label)
                    .focusable(true)
                    .hit()
                    .h(30.0)
                    .px(11.0)
                    .gap(8.0)
                    .center()
                    .radius(CONTROL_RADIUS)
                    .fill(t.accent_fill())
                    .hover(t.accent_strong)
                    .cursor(Cursor::Pointer)
                    .on_press(|s: &mut Launcher, tx: &mut Tx| {
                        if s.save_form() {
                            tx.focus("feature-search", false);
                        }
                    })
                    .child(
                        text(save_label.to_owned())
                            .font(sans(12.0, 600.0))
                            .color(t.on_accent),
                    )
                    .child(
                        row()
                            .h(20.0)
                            .min_w(20.0)
                            .px(5.0)
                            .center()
                            .radius(KEYCAP_RADIUS)
                            .fill(t.on_accent.alpha(0.16))
                            .child(
                                text(platform_ui::enter_key())
                                    .font(mono(10.0, 500.0))
                                    .color(t.on_accent),
                            ),
                    ),
            ),
    );
    pane
}

fn action_keycaps(entry: &ansa_core::action_panel::ActionEntry, t: &Theme) -> El {
    use ansa_core::action_panel::ActionId;

    let mut caps = row().gap(3.0).items_center();
    if entry.id == ActionId::Primary && entry.shortcut.is_none() {
        return caps.child(keycap(platform_ui::enter_key(), *t));
    }
    if let Some(shortcut) = &entry.shortcut {
        for token in shortcut.split(['+', ' ']).filter(|token| !token.is_empty()) {
            let label = match token {
                "Ctrl" if cfg!(target_os = "macos") => "⌘".to_owned(),
                "Alt" if cfg!(target_os = "macos") => "⌥".to_owned(),
                "Shift" if cfg!(target_os = "macos") => "⇧".to_owned(),
                "Up" => "↑".to_owned(),
                "Down" => "↓".to_owned(),
                token if token.len() == 1 => token.to_ascii_uppercase(),
                token => token.to_owned(),
            };
            caps = caps.child(keycap(&label, *t));
        }
    }
    caps
}

fn action_icon(action: ansa_core::action_panel::ActionId, camera: bool) -> Icon {
    use ansa_core::action_panel::ActionId as Id;
    if camera {
        return match action {
            Id::Primary => Icon::Camera,
            Id::CopyTarget => Icon::Mirror,
            Id::QuickLookClipboard | Id::WindowAction(_) => Icon::SwitchCamera,
            Id::OpenClipboardFile => Icon::Image,
            Id::ShowClipboardFile => Icon::Folder,
            Id::CancelRun => Icon::Refresh,
            _ => Icon::Camera,
        };
    }
    match action {
        Id::Primary => Icon::Open,
        Id::CopyTarget | Id::CopyName => Icon::Copy,
        Id::RevealApplication | Id::OpenApplicationWorkingDirectory => Icon::Folder,
        Id::RelaunchApplication => Icon::App,
        Id::RunAsAdministrator | Id::RunAsDifferentUser => Icon::Warning,
        Id::ConfigureCommand | Id::ShowAdvancedOptions | Id::ManageInstalledApps => Icon::Settings,
        Id::DisableApplication => Icon::Close,
        Id::ToggleApplicationGame => Icon::App,
        Id::CreateSnippet | Id::CreateScript => Icon::Plus,
        Id::CycleClipboardFilter | Id::ExtensionSection(_) => Icon::CheckList,
        Id::CopyDeeplink => Icon::Link,
        Id::ToggleFavorite => Icon::Pin,
        Id::MoveFavoriteUp | Id::MoveFavoriteDown => Icon::WindowMove,
        Id::AssignAlias | Id::AssignHotkey => Icon::Doc,
        Id::EditScript => Icon::Code,
        Id::ResetRanking => Icon::Refresh,
        Id::CancelRun => Icon::Close,
        Id::ConfigureWindowCommand | Id::WindowManagementSettings => Icon::Settings,
        Id::DuplicateWindowCommand => Icon::Copy,
        Id::EditClipboard | Id::EditSnippet => Icon::Edit,
        Id::ToggleClipboardPin => Icon::Pin,
        Id::DeleteClipboard | Id::DeleteSnippet | Id::DeleteScript => Icon::Trash,
        Id::DuplicateSnippet | Id::DuplicateScript => Icon::Copy,
        Id::PasteClipboardKeepOpen | Id::PasteClipboardPlainText => Icon::Open,
        Id::CopyClipboardPlainText | Id::CopyClipboardText | Id::CopyClipboardPath => Icon::Copy,
        Id::OpenClipboardFile | Id::ShowClipboardFile => Icon::Open,
        Id::ClearClipboardHistory | Id::DeleteAllClipboard => Icon::Trash,
        Id::QuickLookClipboard => Icon::ClipboardImage,
        Id::MoveClipboardPinUp | Id::MoveClipboardPinDown => Icon::Pin,
        Id::WindowAction(_) | Id::UnixWindowCommand(_) => Icon::WindowLayout,
        Id::ToggleExtension => Icon::CheckList,
        Id::ExtensionAction(_) => Icon::Right,
    }
}

fn action_panel(
    s: &Launcher,
    panel: &ansa_core::action_panel::ActionPanel,
    t: &Theme,
    scale: f32,
) -> El {
    let target_command = match panel.target() {
        PanelTarget::Command { id, .. } => s
            .engine
            .results()
            .iter()
            .chain(s.home.model.rows.iter())
            .find(|command| &command.id == id),
        PanelTarget::Calculator { .. } => None,
    };
    let feature_title = s
        .active_feature_kind()
        .and_then(|_| match s.local.mode.as_ref() {
            Some(FeatureMode::Clipboard(mode)) => mode.selected().map(|row| row.label.clone()),
            Some(FeatureMode::Snippets(mode)) => {
                mode.rows().get(mode.selected()).map(|row| row.name.clone())
            }
            Some(FeatureMode::Scripts(mode)) => mode.selected_row().map(|row| row.name.clone()),
            Some(FeatureMode::Windows(mode)) => mode.selected().map(|row| row.title.clone()),
            Some(FeatureMode::Extensions(mode)) => match &mode.view {
                ExtensionView::Manager => s
                    .selected_manager_extension()
                    .map(|extension| extension.name),
                ExtensionView::Detail { .. } => mode
                    .selected_result()
                    .map(|result| result.title.clone())
                    .or_else(|| {
                        mode.extension_id()
                            .and_then(|id| s.extensions.extension(id))
                            .map(|extension| extension.name.clone())
                    }),
            },
            Some(FeatureMode::Camera(mode)) => {
                mode.selected_name().or_else(|| Some("Camera".to_owned()))
            }
            None => None,
        });
    let target_title = if let Some(title) = feature_title {
        title
    } else {
        match panel.target() {
            PanelTarget::Calculator { expression, .. } => expression.clone(),
            PanelTarget::Command { .. } => target_command
                .map(|command| command.title.clone())
                .unwrap_or_else(|| "Command unavailable".to_owned()),
        }
    };
    let target_changed = !crate::input::action_target_is_current(s, panel.target());
    let camera = s.active_feature_kind() == Some(FeatureKind::Camera);
    let opening_camera = s.active_feature_kind().is_none()
        && target_command
            .is_some_and(|command| command.id.as_str() == crate::daily::CAMERA_COMMAND_ID);
    let mut list = col().w_full().gap(2.0);
    for (index, entry) in panel.visible_entries().iter().enumerate() {
        let selected = panel.selected_index() == Some(index);
        let action = entry.id;
        let glyph = if opening_camera && action == ansa_core::action_panel::ActionId::Primary {
            Icon::Aperture
        } else {
            action_icon(action, camera)
        };
        let target = panel.target().clone();
        list = list.child(
            row()
                .key(format!("action-{index}"))
                .role("button")
                .label(entry.title.clone())
                .hit()
                .w_full()
                .h(36.0)
                .px(10.0)
                .gap(10.0)
                .items_center()
                .radius(ROW_RADIUS)
                .fill(selection_fill(*t, s.glass, selected))
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |s: &mut Launcher, tx: &mut Tx| {
                    s.panel = None;
                    execute_panel_entry(s, action, target.clone(), tx);
                })
                .child(centered_icon(glyph, 36.0, 15.0, t.muted_text, scale))
                .child(
                    text(entry.title.clone())
                        .font(sans(12.5, 500.0).lh(18.0))
                        .color(t.text)
                        .truncate()
                        .grow(1.0),
                )
                .child(action_keycaps(entry, t)),
        );
    }
    if panel.visible_entries().is_empty() {
        list = list.child(
            row().w_full().px(10.0).py(12.0).child(
                text("No matching actions")
                    .font(sans(12.0, 450.0))
                    .color(t.muted_text),
            ),
        );
    }
    let search = text_input(&s.action_edit, sans(12.5, 450.0).lh(18.0))
        .key("action-search")
        .label("Search actions")
        .single_line()
        .grow(1.0)
        .h(32.0)
        .py(6.0)
        .color(t.text)
        .placeholder("Search actions...", t.muted_text)
        .on_edit(|s: &mut Launcher| &mut s.action_edit)
        .on_input_change(|s: &mut Launcher, _tx: &mut Tx| s.on_action_query_changed());
    let mut header = row()
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(8.0)
        .items_center()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .border_layout()
        .child(icon(Icon::Layers.rune(), 14.0).color(t.muted_text))
        .child(
            text(target_title)
                .font(sans(13.0, 600.0).lh(18.0))
                .color(t.text)
                .truncate()
                .grow(1.0),
        );
    if target_changed {
        header = header.child(text("Changed").font(mono(10.0, 500.0)).color(t.danger));
    }
    let mut card = t
        .popup(col(), 18.0)
        .key("action-panel")
        .pin(
            None,
            None,
            Some(FLOATING_FOOTER_INSET),
            Some(FLOATING_FOOTER_INSET + 40.0),
        )
        .w(340.0)
        .gap(0.0)
        .radius(MODAL_RADIUS)
        .continuous_corners()
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 10.0,
            blur: 30.0,
            spread: -4.0,
            color: Color::BLACK.alpha(0.38),
            inset: false,
        })
        .on_press(|_: &mut Launcher, _: &mut Tx| {})
        .child(header)
        .child(
            col()
                .key("action-list")
                .w_full()
                .max_h(260.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(8.0)
                .child(list),
        );
    if camera
        && let Some(FeatureMode::Camera(mode)) = s.local.mode.as_ref()
        && let Some(status) = crate::views::camera::camera_actions_status(mode, t)
    {
        card = card.child(status);
    }
    card = card.child(
        row()
            .w_full()
            .px(10.0)
            .py(8.0)
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
            .border_layout()
            .child(
                row()
                    .w_full()
                    .h(32.0)
                    .px(9.0)
                    .gap(7.0)
                    .items_center()
                    .radius(CONTROL_RADIUS)
                    .fill(t.field)
                    .border(1.0, t.border)
                    .child(centered_icon(Icon::Search, 32.0, 14.0, t.faint, scale))
                    .child(search),
            ),
    );
    el().key("action-panel-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .hit()
        .on_press(|s: &mut Launcher, tx: &mut Tx| {
            s.panel = None;
            match s.active_feature_kind() {
                Some(FeatureKind::Camera) => {}
                Some(_) => tx.focus("feature-search", false),
                None => tx.focus("search", false),
            }
        })
        .child(card)
}

fn execute_panel_entry(
    s: &mut Launcher,
    action: ansa_core::action_panel::ActionId,
    target: PanelTarget,
    tx: &mut Tx,
) {
    crate::input::execute_action_id_pub(s, Some(action), target, tx);
}

fn clipboard_editor(s: &Launcher, t: &Theme) -> El {
    let Some(edit) = s.local.clipboard_edit.as_ref() else {
        return el();
    };
    let mut card = t
        .popup(col(), 18.0)
        .key("clipboard-editor")
        .w(520.0)
        .padding(16.0)
        .gap(10.0)
        .radius(MODAL_RADIUS)
        .continuous_corners()
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 10.0,
            blur: 30.0,
            spread: -4.0,
            color: Color::BLACK.alpha(0.38),
            inset: false,
        });
    card = card.child(
        text("Edit Clipboard Text")
            .font(sans(15.0, 600.0))
            .color(t.text),
    );
    if let Some(error) = &edit.error {
        card = card.child(text(error.clone()).font(sans(11.5, 500.0)).color(t.danger));
    }
    card = card
        .child(
            text_input(&edit.edit, sans(13.0, 450.0).lh(19.0))
                .key("clipboard-edit")
                .label("Clipboard text")
                .min_h(180.0)
                .padding(10.0)
                .radius(CONTROL_RADIUS)
                .fill(t.field)
                .border(1.0, t.border)
                .color(t.text)
                .return_inserts_newline(true)
                .on_edit(|s: &mut Launcher| {
                    &mut s
                        .local
                        .clipboard_edit
                        .as_mut()
                        .expect("editor mounted")
                        .edit
                }),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(ghost_button("clip-edit-cancel", "Cancel", *t, |s, tx| {
                    s.local.clipboard_edit = None;
                    tx.focus("feature-search", false);
                }))
                .child(action_button(
                    "clip-edit-save",
                    "Save",
                    *t,
                    true,
                    |s, _tx| {
                        s.save_clipboard_editor();
                    },
                )),
        );
    modal_overlay(card)
}

fn clipboard_quick_look(s: &Launcher, t: &Theme, scale: f32) -> El {
    let Some(state) = s.local.quick_look.as_ref() else {
        return el();
    };
    let mut body = col()
        .key("quick-look-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(10.0);
    if let Some(media) = state.media.as_ref() {
        if media.is_audio {
            body = body.child(
                col()
                    .key("quick-look-audio")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .center()
                    .gap(10.0)
                    .radius(CARD_RADIUS)
                    .fill(t.surface)
                    .border(1.0, t.border)
                    .child(glyph_tile(Icon::ClipboardFile, 44.0, *t, false, scale))
                    .child(
                        text(media.path.clone())
                            .font(mono(12.0, 450.0))
                            .color(t.text)
                            .truncate()
                            .max_w(560.0),
                    )
                    .child(
                        text(if media.player.is_playing() {
                            "Playing — Space to pause"
                        } else {
                            "Paused — Space to play"
                        })
                        .font(sans(11.5, 500.0))
                        .color(t.muted_text),
                    ),
            );
        } else {
            body = body.child(
                el().key("quick-look-video")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .radius(CARD_RADIUS)
                    .clip_rounded(CARD_RADIUS)
                    .fill(Color::BLACK)
                    .border(1.0, t.border)
                    .child(el().w_full().h_full().video(&media.player, SurfaceFit::Fit)),
            );
        }
    }
    if let Some(pixels) = state.image.as_ref() {
        body = body.child(
            el().key("quick-look-image")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .radius(CARD_RADIUS)
                .clip_rounded(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(el().w_full().h_full().pixels_fit(pixels, SurfaceFit::Fit)),
        );
    }
    let show_text = matches!(
        (&state.text, &state.media, &state.image, state.kind),
        (Some(_), _, _, ClipboardKind::Image) | (Some(_), None, None, _)
    );
    if show_text && let Some(value) = state.text.as_ref() {
        let shown: String = value.chars().take(16_000).collect();
        body = body.child(
            col()
                .key("quick-look-text")
                .w_full()
                .min_h(0.0)
                .max_h(if state.image.is_some() { 120.0 } else { 320.0 })
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(12.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(
                    text(shown)
                        .font(mono(12.0, 450.0).lh(19.0))
                        .color(t.text)
                        .wrap(),
                ),
        );
    }
    if let Some(note) = state.note.as_ref() {
        body = body.child(text(note.clone()).font(sans(12.0, 500.0)).color(t.danger));
    }
    let mut meta = format!("{} · Space ", state.kind.label());
    if state.media.is_some() {
        meta.push_str("play/pause · ");
    }
    meta.push_str("Esc close");
    let header = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(
            text(state.title.clone())
                .font(sans(14.0, 600.0))
                .color(t.text)
                .truncate()
                .grow(1.0),
        )
        .child(text(meta).font(mono(10.5, 450.0)).color(t.muted_text));
    let card = t
        .popup(col(), 18.0)
        .key("clipboard-quick-look")
        .w(720.0)
        .h(460.0)
        .padding(16.0)
        .gap(10.0)
        .radius(MODAL_RADIUS)
        .continuous_corners()
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 10.0,
            blur: 30.0,
            spread: -4.0,
            color: Color::BLACK.alpha(0.38),
            inset: false,
        })
        .child(header)
        .child(body);
    modal_overlay(card)
}

fn spotify_login_prompt(t: &Theme) -> El {
    let configured = ansa_extensions::spotify_login_configured();
    let redirect = ansa_extensions::spotify_login_redirect_uri();
    let surface = if t.glass {
        t.popup(col(), 18.0)
    } else {
        col().fill(t.surface).border(1.0, t.border_strong)
    };
    let mut card = surface
        .key("spotify-login-prompt")
        .w(440.0)
        .padding(20.0)
        .gap(11.0)
        .radius(MODAL_RADIUS)
        .continuous_corners()
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 10.0,
            blur: 30.0,
            spread: -4.0,
            color: Color::BLACK.alpha(0.38),
            inset: false,
        })
        .child(
            text("Log in with Spotify")
                .font(sans(18.0, 650.0))
                .color(t.text),
        )
        .child(
            text(
                "Connect your Spotify account to search tracks, albums, artists and playlists with your own account. Login opens in your browser using Spotify's PKCE flow; tokens are sealed in the OS credential vault.",
            )
            .font(sans(12.5, 450.0))
            .color(t.muted_text)
            .wrap(),
        );
    if configured {
        card = card.child(
            text(format!("Loopback redirect: {redirect}"))
                .font(mono(10.5, 450.0))
                .color(t.faint)
                .wrap(),
        );
    } else {
        card = card.child(
            col()
                .w_full()
                .padding(10.0)
                .gap(3.0)
                .radius(10.0)
                .fill(t.surface_raised.alpha(if t.dark { 0.55 } else { 0.5 }))
                .border(1.0, t.border)
                .child(
                    text("Setup needed before login")
                        .font(sans(12.0, 600.0))
                        .color(t.text),
                )
                .child(
                    text(format!(
                        "Set ANSA_SPOTIFY_CLIENT_ID and add {redirect} as a redirect URI in your Spotify developer app. PKCE accepts any loopback port with the same path."
                    ))
                    .font(sans(11.5, 450.0))
                    .color(t.muted_text)
                    .wrap(),
                ),
        );
    }
    card = card.child(
        row()
            .w_full()
            .justify_end()
            .gap(8.0)
            .child(ghost_button(
                "spotify-login-later",
                "Not now",
                *t,
                |s, tx| {
                    s.dismiss_spotify_login_prompt();
                    tx.focus("feature-search", false);
                },
            ))
            .child(action_button(
                "spotify-login-accept",
                "Log in",
                *t,
                true,
                |s, _tx| {
                    s.accept_spotify_login_prompt();
                },
            )),
    );
    modal_overlay(card)
}

fn clipboard_confirm(s: &Launcher, t: &Theme) -> El {
    let Some(action) = s.local.clipboard_confirm else {
        return el();
    };
    let (title, body) = match action {
        crate::features::ClipboardConfirm::ClearHistory => (
            "Clear clipboard history?",
            "This removes unpinned clipboard entries from this device. Pinned items are kept.",
        ),
        crate::features::ClipboardConfirm::DeleteAll => (
            "Delete all clipboard items?",
            "This permanently removes every unpinned clipboard entry from this profile. Pinned items are kept.",
        ),
    };
    let card = t
        .popup(col(), 18.0)
        .key("clipboard-confirm")
        .w(400.0)
        .padding(18.0)
        .gap(10.0)
        .radius(MODAL_RADIUS)
        .continuous_corners()
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 10.0,
            blur: 30.0,
            spread: -4.0,
            color: Color::BLACK.alpha(0.38),
            inset: false,
        })
        .child(text(title).font(sans(15.0, 600.0)).color(t.text))
        .child(
            text(body)
                .font(sans(12.5, 450.0))
                .color(t.muted_text)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(ghost_button("confirm-cancel", "Cancel", *t, |s, tx| {
                    s.local.clipboard_confirm = None;
                    tx.focus("feature-search", false);
                }))
                .child(action_button(
                    "confirm-clear",
                    "Clear",
                    *t,
                    true,
                    |s, _tx| {
                        s.confirm_clipboard_action(true);
                    },
                )),
        );
    modal_overlay(card)
}

fn alias_editor(s: &Launcher, t: &Theme) -> El {
    let Some(target) = &s.home.alias_target else {
        return el();
    };
    let card = t
        .popup(col(), 18.0)
        .key("alias-editor")
        .w(360.0)
        .padding(16.0)
        .gap(10.0)
        .radius(MODAL_RADIUS)
        .continuous_corners()
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 10.0,
            blur: 30.0,
            spread: -4.0,
            color: Color::BLACK.alpha(0.38),
            inset: false,
        })
        .child(
            text(format!("Alias for {}", target.as_str()))
                .font(sans(14.0, 600.0))
                .color(t.text),
        )
        .child(
            text_input(&s.alias_edit, sans(13.0, 450.0))
                .key("alias-input")
                .label("Alias")
                .single_line()
                .w_full()
                .h(36.0)
                .px(10.0)
                .py(8.0)
                .radius(CONTROL_RADIUS)
                .fill(t.field)
                .border(1.0, t.border)
                .color(t.text)
                .placeholder("Type an alias…", t.muted_text)
                .on_edit(|s: &mut Launcher| &mut s.alias_edit),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .justify_end()
                .child(ghost_button("alias-cancel", "Cancel", *t, |s, _tx| {
                    s.home.alias_target = None;
                    s.alias_edit = rune::TextEdit::new("");
                }))
                .child(action_button("alias-save", "Save", *t, true, |s, _tx| {
                    s.save_alias()
                })),
        );
    modal_overlay(card)
}

fn modal_overlay(content: El) -> El {
    el().key("modal")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(Color::BLACK.alpha(0.34))
        .child(content)
}

fn deeplink_confirm_button<F>(
    key: &'static str,
    label: &'static str,
    primary: bool,
    focused: bool,
    t: Theme,
    f: F,
) -> El
where
    F: Fn(&mut Launcher, &mut Tx) + 'static,
{
    let fill = if primary {
        if focused {
            t.accent_strong
        } else {
            t.accent_fill()
        }
    } else if focused {
        t.selected(t.glass)
    } else {
        t.tile
    };
    let ink = if primary { t.on_accent } else { t.text };
    let border = if focused {
        t.accent
    } else if primary {
        CLEAR
    } else {
        t.border
    };
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .hit()
        .h(32.0)
        .px(14.0)
        .center()
        .radius(CONTROL_RADIUS)
        .fill(fill)
        .border(if focused { 1.5 } else { 1.0 }, border)
        .hover(if primary { t.accent_strong } else { t.hover })
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| f(s, tx))
        .child(text(label).font(sans(12.0, 600.0)).color(ink))
}

fn deeplink_confirm_card(confirm: &crate::app::DeeplinkConfirm, t: &Theme, scale: f32) -> El {
    use crate::app::DeeplinkConfirmFocus;
    let runnable = confirm.runnable;
    let run_focused = runnable && confirm.focus == DeeplinkConfirmFocus::Run;
    let cancel_focused = !run_focused;
    let glyph = if runnable { Icon::Link } else { Icon::Warning };
    let mut card = t
        .popup(col(), 18.0)
        .key("deeplink-confirm")
        .w(460.0)
        .gap(0.0)
        .radius(MODAL_RADIUS)
        .continuous_corners()
        .box_shadow(rune::Shadow {
            x: 0.0,
            y: 10.0,
            blur: 30.0,
            spread: -4.0,
            color: Color::BLACK.alpha(0.38),
            inset: false,
        })
        .on_press(|_: &mut Launcher, _: &mut Tx| {});
    let header = row()
        .w_full()
        .px(16.0)
        .py(14.0)
        .gap(12.0)
        .items_center()
        .child(
            el().size(34.0, 34.0)
                .center()
                .radius(CONTROL_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(centered_icon(glyph, 34.0, 17.0, t.muted_text, scale)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(confirm.title.clone())
                        .font(sans(15.0, 600.0).lh(20.0))
                        .color(t.text)
                        .truncate(),
                )
                .child(
                    text(if runnable {
                        "External command link"
                    } else {
                        "Command link"
                    })
                    .font(mono(10.5, 500.0))
                    .color(t.faint),
                ),
        );
    let mut body = col().w_full().px(16.0).pb(14.0).gap(10.0).child(
        text(confirm.detail.clone())
            .font(sans(12.5, 450.0).lh(18.0))
            .color(t.muted_text)
            .wrap(),
    );
    if let Some(url) = &confirm.url {
        body = body.child(
            el().w_full()
                .px(10.0)
                .py(8.0)
                .radius(CONTROL_RADIUS)
                .fill(t.field)
                .border(1.0, t.border)
                .child(
                    text(url.clone())
                        .font(mono(10.5, 450.0).lh(16.0))
                        .color(t.muted_text)
                        .truncate(),
                ),
        );
    }
    let mut footer = row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .items_center()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .border_layout()
        .child(
            text(if runnable {
                "Tab selects · Enter confirms · Esc cancels"
            } else {
                "Enter or Esc closes"
            })
            .font(mono(10.0, 450.0))
            .color(t.faint)
            .grow(1.0),
        )
        .child(deeplink_confirm_button(
            "deeplink-cancel",
            if runnable { "Cancel" } else { "Close" },
            false,
            cancel_focused,
            *t,
            |s, tx| s.cancel_deeplink_confirm(tx),
        ));
    if runnable {
        footer = footer.child(deeplink_confirm_button(
            "deeplink-run",
            "Run",
            true,
            run_focused,
            *t,
            |s, tx| s.run_deeplink_confirm(tx),
        ));
    }
    card = card.child(header).child(body).child(footer);
    el().key("deeplink-confirm-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(Color::BLACK.alpha(0.34))
        .on_press(|_: &mut Launcher, _: &mut Tx| {})
        .child(card)
}

fn detail_panel(detail: &str, t: &Theme) -> El {
    col()
        .key("detail")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(20.0)
        .gap(12.0)
        .child(text("About ansa").font(sans(18.0, 600.0)).color(t.text))
        .child(
            el().w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .padding(14.0)
                .radius(CARD_RADIUS)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(
                    text(detail.to_owned())
                        .font(mono(11.5, 450.0).lh(18.0))
                        .color(t.muted_text)
                        .wrap(),
                ),
        )
        .child(row().w_full().justify_end().gap(8.0).child(action_button(
            "detail-close",
            "Close",
            *t,
            true,
            |s, _tx| s.detail = None,
        )))
}

fn setup_shortcut_label(shortcut: ansa_onboarding::Shortcut) -> String {
    ansa_platform_api::hotkey::HotkeyBinding::parse(&shortcut.display())
        .map(|binding| binding.display(ansa_platform_api::host_lifecycle::HostBackend::current()))
        .unwrap_or_else(|_| shortcut.display())
}

fn setup_keycaps(label: &str, t: &Theme) -> El {
    let mut keys = row().gap(4.0).items_center();
    for token in label.split('+') {
        keys = keys.child(keycap(token.trim(), *t));
    }
    keys
}

fn setup_control_row(
    s: &Launcher,
    setup: &crate::setup::SetupState,
    index: usize,
    control: crate::daily::SetupControl,
    step: ansa_onboarding::Step,
    focused: bool,
    t: &Theme,
) -> El {
    use crate::daily::SetupControl as Control;
    let candidate = setup.session.candidate;
    let launch_verified = setup.session.launch_verified();
    let launch_target =
        crate::daily::find_launch_target(s.engine.catalog(), s.engine.selected_id())
            .map(|(_, title)| title);
    let launch_target = launch_target.as_deref();
    let glass = s.glass;
    let (title, subtitle, chord) = match control {
        Control::Preset(shortcut) => {
            let label = setup_shortcut_label(shortcut);
            (label.clone(), "Use this shortcut".to_owned(), Some(label))
        }
        Control::Continue if step == ansa_onboarding::Step::Shortcut => {
            let label = setup_shortcut_label(candidate);
            (label.clone(), "Use this shortcut".to_owned(), Some(label))
        }
        Control::Continue if step == ansa_onboarding::Step::Welcome => (
            "Start setup".to_owned(),
            "Choose a shortcut, then try a launch".to_owned(),
            None,
        ),
        Control::Continue | Control::Finish if step == ansa_onboarding::Step::TryLaunch => {
            if launch_verified {
                (
                    "Finish setup".to_owned(),
                    "Close setup and save your choices".to_owned(),
                    None,
                )
            } else {
                (
                    "Finish without testing".to_owned(),
                    "Record the skipped launch test and close setup".to_owned(),
                    None,
                )
            }
        }
        Control::Continue => ("Continue".to_owned(), "Save and continue".to_owned(), None),
        Control::Finish => ("Finish".to_owned(), "Save and close setup".to_owned(), None),
        Control::RecordShortcut => (
            "Record your own…".to_owned(),
            "Press any key combination".to_owned(),
            None,
        ),
        Control::TestLaunch => (
            launch_target
                .map(|title| format!("Open {title}"))
                .unwrap_or_else(|| "Test launch".to_owned()),
            "Runs a real application launch".to_owned(),
            None,
        ),
        Control::Skip => (
            "Skip".to_owned(),
            "Continue with a recorded warning".to_owned(),
            None,
        ),
        Control::Reset => (
            "Reset setup".to_owned(),
            "Clear saved setup progress".to_owned(),
            None,
        ),
        Control::Close => ("Close".to_owned(), "Leave setup".to_owned(), None),
    };
    let mut line = row()
        .key(format!("setup-row-{index}"))
        .role("button")
        .label(title.clone())
        .focusable(true)
        .hit()
        .w_full()
        .min_h(46.0)
        .px(12.0)
        .py(6.0)
        .gap(12.0)
        .items_center()
        .radius(ROW_RADIUS)
        .fill(if focused { t.selected(glass) } else { t.tile })
        .border(1.0, if focused { t.border_strong } else { t.border })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| s.setup_activate(control, tx))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .justify_center()
                .child(
                    text(title)
                        .font(sans(13.5, if focused { 600.0 } else { 500.0 }))
                        .color(t.text)
                        .truncate(),
                )
                .child(
                    text(subtitle)
                        .font(sans(11.0, 450.0))
                        .color(t.muted_text)
                        .truncate(),
                ),
        );
    if let Some(chord) = chord {
        line = line.child(setup_keycaps(&chord, t));
    }
    line.child(
        el().size(7.0, 7.0)
            .radius(4.0)
            .fill(if focused { t.accent } else { CLEAR }),
    )
}

fn setup_footer_button<F>(
    key: &'static str,
    label: &'static str,
    t: Theme,
    glass: bool,
    focused: bool,
    f: F,
) -> El
where
    F: Fn(&mut Launcher, &mut Tx) + 'static,
{
    row()
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .hit()
        .h(30.0)
        .px(12.0)
        .center()
        .gap(5.0)
        .radius(CONTROL_RADIUS)
        .fill(if focused { t.selected(glass) } else { t.tile })
        .border(1.0, if focused { t.border_strong } else { t.border })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(move |s: &mut Launcher, tx: &mut Tx| f(s, tx))
        .child(
            el().size(6.0, 6.0)
                .radius(3.0)
                .fill(if focused { t.accent } else { CLEAR }),
        )
        .child(
            text(label)
                .font(sans(12.0, if focused { 600.0 } else { 550.0 }))
                .color(t.text),
        )
}

fn setup_card(s: &Launcher, setup: &crate::setup::SetupState, t: &Theme, scale: f32) -> El {
    let registered = s.hotkeys.primary_registered();
    let view = setup.session.view(registered);
    let controls = setup.session.controls();
    let focused = setup.session.focused();
    let step = view.step;
    let recording = setup.session.recording;
    let launch_target =
        crate::daily::find_launch_target(s.engine.catalog(), s.engine.selected_id())
            .map(|(_, title)| title);
    let mut card = col()
        .key("setup")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(26.0)
        .gap(12.0);
    card = card
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(text("ansa").font(sans(12.0, 600.0)).color(t.muted_text))
                .child(spacer())
                .child(row().gap(5.0).children((0..4).map(|index| {
                    el().w(22.0)
                        .h(4.0)
                        .radius(2.0)
                        .fill(if index <= step.index().min(3) {
                            t.accent
                        } else {
                            t.surface_raised
                        })
                }))),
        )
        .child(text(step_title(step)).font(sans(24.0, 650.0)).color(t.text))
        .child(
            text(step_body(step))
                .font(sans(13.0, 450.0).lh(19.0))
                .color(t.muted_text)
                .wrap(),
        );

    if recording {
        card = card.child(
            col()
                .w_full()
                .grow(1.0)
                .center()
                .gap(10.0)
                .padding(24.0)
                .radius(CARD_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border_strong)
                .child(
                    text("Press a key combination")
                        .font(sans(18.0, 600.0))
                        .color(t.text),
                )
                .child(
                    text("Hold at least one modifier and press a letter, number, function key or Space.")
                        .font(sans(12.0, 450.0))
                        .color(t.muted_text)
                        .wrap()
                        .align(rune::Align::Center),
                )
                .child(setup_keycaps(
                    &setup_shortcut_label(setup.session.candidate),
                    t,
                ))
                .child(
                    text("Esc cancels and keeps the current shortcut.")
                        .font(sans(11.0, 450.0))
                        .color(t.faint),
                ),
        );
        if let Some(message) = setup.session.message() {
            card = card.child(
                text(message.to_owned())
                    .font(sans(12.0, 500.0))
                    .color(t.danger)
                    .wrap(),
            );
        }
        return card.child(row().w_full().justify_end().child(ghost_button(
            "setup-recording-cancel",
            "Cancel recording",
            *t,
            |s, tx| s.setup_activate(crate::daily::SetupControl::Close, tx),
        )));
    }

    let mut body = col()
        .key("setup-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .gap(8.0);
    if step == ansa_onboarding::Step::TryLaunch
        && let Some(title) = launch_target.as_ref()
    {
        body = body.child(
            row()
                .w_full()
                .items_center()
                .gap(10.0)
                .padding(10.0)
                .radius(CARD_RADIUS)
                .fill(t.tile)
                .border(1.0, t.border)
                .child(glyph_tile(Icon::App, 28.0, *t, false, scale))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(
                            text("Test application")
                                .font(mono(10.5, 500.0))
                                .color(t.faint),
                        )
                        .child(
                            text(title.clone())
                                .font(sans(13.0, 550.0))
                                .color(t.text)
                                .truncate(),
                        ),
                ),
        );
    }

    if let Some(message) = setup.session.message() {
        body = body.child(
            text(message.to_owned())
                .font(sans(12.0, 500.0))
                .color(t.muted_text)
                .wrap(),
        );
    }

    let mut rows = col().w_full().gap(6.0);
    let mut index = 0usize;
    for control in &controls {
        if matches!(
            *control,
            crate::daily::SetupControl::Skip
                | crate::daily::SetupControl::Reset
                | crate::daily::SetupControl::Close
        ) {
            continue;
        }
        rows = rows.child(setup_control_row(
            s,
            setup,
            index,
            *control,
            step,
            focused == Some(*control),
            t,
        ));
        index += 1;
    }
    body = body.child(rows);
    card = card.child(body);

    let mut footer = row().w_full().gap(8.0).items_center();
    if controls.contains(&crate::daily::SetupControl::Close) {
        let back_label = if step == ansa_onboarding::Step::Welcome {
            "Set up later"
        } else {
            setup.session.back_label()
        };
        footer = footer.child(setup_footer_button(
            "setup-footer-close",
            back_label,
            *t,
            s.glass,
            focused == Some(crate::daily::SetupControl::Close),
            |s, tx| s.setup_activate(crate::daily::SetupControl::Close, tx),
        ));
    }
    if controls.contains(&crate::daily::SetupControl::Skip) {
        footer = footer.child(setup_footer_button(
            "setup-footer-skip",
            "Skip",
            *t,
            s.glass,
            focused == Some(crate::daily::SetupControl::Skip),
            |s, tx| s.setup_activate(crate::daily::SetupControl::Skip, tx),
        ));
    }
    if controls.contains(&crate::daily::SetupControl::Reset) {
        footer = footer.child(setup_footer_button(
            "setup-footer-reset",
            "Reset setup",
            *t,
            s.glass,
            focused == Some(crate::daily::SetupControl::Reset),
            |s, tx| s.setup_activate(crate::daily::SetupControl::Reset, tx),
        ));
    }
    footer = footer.child(spacer()).child(
        text(format!(
            "↑↓ navigate · {} select · Esc back",
            platform_ui::enter_key()
        ))
        .font(mono(10.0, 450.0))
        .color(t.faint),
    );
    card.child(footer)
}
