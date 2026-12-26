//! Native startup and interaction smoke markers.

use rune::Tx;

use crate::Launcher;

pub(crate) const STARTUP_MARKER: &str =
    "Ansa native startup smoke: window opened and two Rune frames reached, exiting with success.";

pub(crate) fn startup_marker() {
    println!("{STARTUP_MARKER}");
}

const SMOKE_WASM: &[u8] = include_bytes!("../tests/fixtures/smoke.wasm");

fn smoke_color_package() -> String {
    let sha = ansa_extensions::sha256_hex(SMOKE_WASM);
    format!(
        r#"{{
    "schema_version": 1,
    "id": "color",
    "name": "Color Picker",
    "version": "2.0.0",
    "description": "Convert, name and save colors.",
    "author": "ansa",
    "icon": "palette",
    "keywords": ["color", "colour", "colors", "hex", "palette"],
    "placeholder": "Enter a color like #ff6600",
    "runtime": "wasm",
    "wasm": {{ "entry": "smoke.wasm", "sha256": "{sha}" }},
    "permissions": ["clipboard", "state"],
    "commands": [{{ "title": "Convert colors", "subtitle": "HEX, RGB, HSL and CSS names" }}]
}}"#
    )
}

fn smoke_spotify_package() -> String {
    let sha = ansa_extensions::sha256_hex(SMOKE_WASM);
    format!(
        r#"{{
    "schema_version": 1,
    "id": "spotify",
    "name": "Spotify",
    "version": "2.0.0",
    "description": "Control playback and search Spotify.",
    "author": "ansa",
    "icon": "play",
    "keywords": ["spotify"],
    "placeholder": "Search Spotify",
    "runtime": "wasm",
    "wasm": {{ "entry": "smoke.wasm", "sha256": "{sha}" }},
    "permissions": ["open_links", "open_app_links", "network", "media_controls", "spotify_account"],
    "allowed_hosts": ["api.spotify.com"],
    "commands": [{{ "title": "Account login", "subtitle": "Log in with Spotify" }}]
}}"#
    )
}

/// Runs deterministic in-process checks against the real launcher state.
pub(crate) fn run(s: &mut Launcher, tx: &mut Tx) {
    s.setup = None;
    let mut stages = 0usize;
    let mut failures = Vec::new();
    let mut check = |name: &str, ok: bool| {
        stages += 1;
        if !ok {
            failures.push(name.to_owned());
        }
    };
    check("built-in catalog loaded", s.engine.catalog().len() >= 4);
    let about_id = ansa_domain::CommandId::builtin(ansa_domain::BuiltinCommand::About);
    check(
        "canonical About deeplink resolves in the live catalog",
        s.resolve_linkable_root_command(&about_id)
            .and_then(|command| ansa_alpha::deeplink::command_url(&command))
            .as_deref()
            == Some("ansa://command/?id=builtin%3Aabout"),
    );
    let camera_command = s
        .engine
        .catalog()
        .iter()
        .find(|command| command.id.as_str() == crate::daily::CAMERA_COMMAND_ID);
    check(
        "open camera command is listed without opening hardware",
        camera_command.is_some_and(|command| {
            command.title == "Open Camera"
                && matches!(
                    &command.kind,
                    ansa_domain::CommandKind::Feature { namespace } if namespace == "camera"
                )
        }),
    );
    check(
        "home rows assembled",
        !s.home.model.rows.is_empty() || s.demo,
    );
    check("theme tokens present", s.theme().text.a > 0.0);
    // Catalog extensions start absent; install test fixtures through the same
    // validated package path the UI store uses.
    let initially_empty = s.extensions.extensions().is_empty();
    let installed = s
        .extensions
        .install_catalog_package(&smoke_color_package(), SMOKE_WASM)
        .is_ok()
        && s.extensions
            .install_catalog_package(&smoke_spotify_package(), SMOKE_WASM)
            .is_ok();
    s.rebuild_feature_providers();
    s.resync_search();
    check(
        "catalog extensions install on demand",
        initially_empty && installed && s.extensions.extensions().len() == 2,
    );
    // Open each feature surface and return to root.
    for (kind, name) in [
        (crate::features::FeatureKind::Clipboard, "clipboard"),
        (crate::features::FeatureKind::Snippets, "snippets"),
        (crate::features::FeatureKind::Scripts, "scripts"),
        (crate::features::FeatureKind::Windows, "windows"),
        (crate::features::FeatureKind::Extensions, "extensions"),
    ] {
        s.enter_feature(kind, "", tx);
        check(
            &format!("{name} mode opens"),
            s.active_feature_kind() == Some(kind),
        );
        s.leave_feature(tx);
        check(
            &format!("{name} mode closes"),
            s.active_feature_kind().is_none(),
        );
    }
    // Query routing.
    s.query = rune::TextEdit::new("=2+2");
    s.on_query_changed(tx);
    check(
        "calculator query routes",
        matches!(
            ansa_core::query::route_query(&s.query.text),
            ansa_core::query::QueryRoute::Calculator(Ok(_))
        ),
    );
    s.query = rune::TextEdit::new("clipboard");
    s.on_query_changed(tx);
    check(
        "typed clipboard prefix enters mode",
        s.active_feature_kind() == Some(crate::features::FeatureKind::Clipboard),
    );
    s.leave_feature(tx);
    s.query = rune::TextEdit::new("color #ff6600");
    s.on_query_changed(tx);
    check(
        "typed extension scope enters detail",
        s.active_feature_kind() == Some(crate::features::FeatureKind::Extensions)
            && s.extension_placeholder().contains("color"),
    );
    let color_ready = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode))
            if mode.selected_result().is_some_and(|result| result.title == "#FF6600")
    );
    check("color picker returns live conversions", color_ready);
    let sections = s.extension_section_options();
    check(
        "color picker exposes section filters",
        sections.iter().any(|section| section == "Formats")
            && sections.iter().any(|section| section == "Variations"),
    );
    s.toggle_extension_filter();
    let filter_opened = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode)) if mode.filter_open
    );
    check("extension filter menu opens", filter_opened);
    s.set_extension_section_filter(Some("Variations".to_owned()));
    let filtered = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode))
            if !mode.results.is_empty()
                && mode.results.iter().all(|result| result.section.as_deref() == Some("Variations"))
                && !mode.filter_open
    );
    check("extension section filter narrows results", filtered);
    s.set_extension_section_filter(None);
    let restored = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode))
            if mode.results.len() == mode.all_results.len()
                && mode.results.iter().any(|result| result.title == "#FF6600")
    );
    check("extension filter clears to all results", restored);
    crate::input::toggle_actions(s, tx);
    let save_key = s.panel.as_ref().and_then(|panel| {
        panel
            .visible_entries()
            .iter()
            .find(|entry| entry.title == "Save Color")?
            .shortcut
            .as_deref()?
            .strip_prefix("Ctrl+Shift+")?
            .chars()
            .next()
    });
    check(
        "color actions expose a Save Color shortcut",
        save_key.is_some(),
    );
    if let Some(key) = save_key {
        let modifiers = if cfg!(target_os = "macos") {
            rune::Mods::CMD | rune::Mods::LOGO
        } else {
            rune::Mods::CMD | rune::Mods::CTRL
        };
        crate::input::key_capture(
            s,
            &rune::KeyEvent {
                key: rune::Key::Command(key.to_ascii_lowercase()),
                mods: modifiers | rune::Mods::SHIFT,
            },
            tx,
        );
    }
    check(
        "save color action updates favorites",
        s.extensions
            .saved_colors()
            .iter()
            .any(|color| color.hex == "#FF6600"),
    );
    s.leave_feature(tx);
    s.query = rune::TextEdit::new("extensions");
    s.on_query_changed(tx);
    check(
        "typed extensions prefix enters manager",
        s.active_feature_kind() == Some(crate::features::FeatureKind::Extensions)
            && matches!(
                s.local.mode.as_ref(),
                Some(crate::features::FeatureMode::Extensions(mode))
                    if mode.is_manager() && mode.row_count == 3
            ),
    );
    s.leave_feature(tx);
    s.query = rune::TextEdit::new("spotify ");
    s.on_query_changed(tx);
    let login_row = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode))
            if mode.results.iter().any(|result| {
                result.action == ansa_extensions::ExtensionAction::SpotifyLogin
            })
    );
    check("spotify hub exposes account login", login_row);
    let prompt_open = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode)) if mode.login_prompt
    );
    check("spotify first open asks for login", prompt_open);
    s.dismiss_spotify_login_prompt();
    let prompt_closed = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode)) if !mode.login_prompt
    ) && s.extensions.spotify_login_prompted();
    check("spotify login prompt dismissal persists", prompt_closed);
    s.extensions
        .set_spotify_session(Some("Demo Listener".to_owned()));
    s.refresh_extension_mode(String::new());
    let logged_in = matches!(
        s.local.mode.as_ref(),
        Some(crate::features::FeatureMode::Extensions(mode))
            if mode.results.iter().any(|result| {
                result.action == ansa_extensions::ExtensionAction::SpotifyLogout
            }) && mode
                .notice
                .as_deref()
                .is_some_and(|notice| notice.contains("Demo Listener"))
    );
    check("spotify login state updates hub", logged_in);
    s.extensions.set_spotify_session(None);
    s.refresh_extension_mode(String::new());
    s.leave_feature(tx);

    s.query = rune::TextEdit::new("confetti");
    s.on_query_changed(tx);
    let confetti_selected = s.engine.selected().is_some_and(|command| {
        command.kind == ansa_domain::CommandKind::Builtin(ansa_domain::BuiltinCommand::Confetti)
    });
    if confetti_selected {
        crate::input::activate(s, tx);
    }
    check(
        "confetti search activation dismisses the launcher",
        confetti_selected && !s.visible && !s.confetti_overlays.is_empty(),
    );

    println!(
        "Ansa interaction smoke: {}/{} stages passed{}",
        stages - failures.len(),
        stages,
        if failures.is_empty() {
            String::new()
        } else {
            format!(" (failed: {})", failures.join(", "))
        }
    );
    tx.quit();
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use crate::{Launcher, app, theme};

    #[test]
    fn quick_ai_attachment_glyph_paints_at_button_center() {
        let profile = tempfile::tempdir().expect("temporary profile");
        for scale in [1.0, 1.25] {
            let args = app::LaunchArgs {
                data_dir: profile.path().to_path_buf(),
                data_dir_overridden: false,
                demo: false,
                light: true,
                glass: false,
                startup_smoke: true,
                interaction_smoke: false,
                a11y_fixture: false,
                setup_requested: false,
                fixture_run: true,
            };
            let app = rune::App::new(app::main_spec());
            let handle = app.handle();
            let init_handle = handle.clone();
            let size = (
                theme::WIDTH + 2.0 * theme::SHELL_MARGIN,
                theme::HEADER_HEIGHT + theme::CONTENT_HEIGHT + 2.0 * theme::SHELL_MARGIN,
            );
            let mut runtime = app
                .init(move || Launcher::new(init_handle, args, Arc::new(Mutex::new(None))))
                .headless_runtime(size, rune::Env::new(true, scale));
            handle.update(|launcher, tx| {
                launcher.ai.config.enabled = true;
                launcher.open_quick_ai("", tx);
            });
            runtime.frame(0.0);

            let button = runtime
                .elements()
                .into_iter()
                .find(|element| element.key.as_deref() == Some("ai-plus"))
                .expect("Quick AI attachment button");
            let [left, top, width, height] = button.rect.map(|value| value * scale);
            let [x, y, w, h] = runtime
                .instances()
                .iter()
                .find(|instance| {
                    let [x, y, w, h] = instance.rect;
                    instance.params[1] == rune::render::KIND_GLYPH
                        && x >= left
                        && x + w <= left + width
                        && y >= top
                        && y + h <= top + height
                })
                .expect("glyph drawn inside the attachment button")
                .rect;
            let offset_x = (x + w / 2.0) - (left + width / 2.0);
            let offset_y = (y + h / 2.0) - (top + height / 2.0);
            assert!(
                offset_x.abs() < 0.1 && offset_y.abs() < 0.1,
                "attachment glyph offset ({offset_x}, {offset_y}) at {scale}×"
            );
        }
    }
}
