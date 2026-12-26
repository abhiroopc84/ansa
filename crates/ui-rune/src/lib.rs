//! The Ansa Rune desktop shell.
//!
//! Rune renders the launcher, its feature surfaces and the Settings window;
//! platform integration stays in the non-UI `ansa-*` crates. The visual
//! language is Liquid Glass (native materials on macOS 26, Windows 11 Acrylic
//! and Wayland blur where available, with translucent gradients elsewhere).

use std::sync::Arc;

use rune::CloseResponse;

mod ai;
mod app;
mod confetti;
mod daily;
mod demo;
mod extension_logos;
mod extensions;
mod extensions_remote;
mod features;
mod home;
mod hotkeys;
mod icon_tile;
mod icons;
mod input;
mod link_preview;
mod ocr_worker;
mod platform_ui;
mod recorder;
mod result_groups;
mod result_presentation;
mod settings;
mod setup;
mod smoke;
mod summon;
mod theme;
mod views;
mod window_editor;

pub(crate) use app::Launcher;

/// Borrow the launching terminal's console when the process was started from
/// one.
///
/// The desktop binary is a GUI-subsystem application so that launching it from
/// the installer or Explorer never opens a terminal; this restores console
/// output for a shell launch without ever allocating a console window.
pub fn attach_console() {
    #[cfg(windows)]
    ansa_platform_windows::attach_parent_console();
}

/// The released product version, read from the repository's VERSION file.
pub const RELEASE_VERSION: &str = include_str!("../../../VERSION");

/// Trimmed release version, for display.
pub fn release_version() -> &'static str {
    RELEASE_VERSION.trim()
}

/// The About surface's text.
pub fn about_text() -> String {
    format!(
        "ansa {version}\n\n\
         A little less friction. A little more flow.\n\n\
         A free, open-source, local-first keyboard launcher for Windows, macOS and Linux. \
         Rust core, native renderer, no webview, no account and no query telemetry.\n\n\
         Apache-2.0 · Rune (Anomaly) · {platform}\n\n\
         Project        https://github.com/ansalabs/ansa\n\
         Documentation  https://github.com/ansalabs/ansa/tree/main/docs\n\
         Report an issue  https://github.com/ansalabs/ansa/issues/new/choose\n\
         Releases       https://github.com/ansalabs/ansa/releases\n\
         Privacy        https://github.com/ansalabs/ansa/blob/main/PRIVACY.md\n\
         License        https://github.com/ansalabs/ansa/blob/main/LICENSE\n\
         Third-party notices  https://github.com/ansalabs/ansa/blob/main/THIRD_PARTY_NOTICES.md\n\n\
         {status}\n\n\
         This build is an alpha: not code-signed, no auto-update, and no screen-reader or \
         physical-IME acceptance yet. See the known limitations page before relying on it \
         for anything important.",
        version = release_version(),
        platform = crate::platform_ui::platform_name(),
        status = crate::views::scaffold_status()
    )
}

/// The Windows icon resource for this build (ids fixed by `apps/desktop/build.rs`):
/// development builds use the blueprint dev icon, prerelease builds the alpha
/// icon, and stable builds the dark/light theme tile.
#[cfg(any(windows, test))]
fn app_icon_resource(version: &str, development: bool, light: bool) -> u16 {
    const DARK: u16 = 1;
    const LIGHT: u16 = 2;
    const DEV: u16 = 3;
    const ALPHA: u16 = 4;
    if development {
        DEV
    } else if version.contains('-') {
        ALPHA
    } else if light {
        LIGHT
    } else {
        DARK
    }
}

/// Run the desktop launcher.
pub fn run() -> Result<(), String> {
    rune::set_app_id("dev.ansa.launcher");
    rune::url_schemes([ansa_alpha::deeplink::SCHEME]);
    let args = app::LaunchArgs::from_env();
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let link_args: Vec<&String> = argv
        .iter()
        .filter(|arg| ansa_alpha::deeplink::is_deeplink_arg(arg))
        .collect();
    let real_launch = !args.demo && !args.fixture_run;
    if !link_args.is_empty() {
        if !real_launch {
            return Err("ansa: links can't be combined with demo or test launches.".to_owned());
        }
        if argv.len() != 1 || link_args.len() != 1 {
            return Err("Pass a single ansa: link with no other arguments.".to_owned());
        }
        ansa_alpha::deeplink::parse(link_args[0])
            .map_err(|error| format!("Invalid ansa: link: {error}"))?;
    }
    if real_launch {
        let instance_id = app::instance_id_for(&args);
        if !rune::single_instance(&instance_id) {
            return Ok(());
        }
    }
    #[cfg(windows)]
    rune::set_app_icon_resource(app_icon_resource(
        release_version(),
        cfg!(debug_assertions),
        args.light,
    ));
    rune::run_windows(move |_displays| {
        let spec = app::main_spec();
        let app = rune::App::new(spec)
            .keep_running()
            .modifier_keys()
            .on_open_url(crate::input::on_open_url)
            .on_reopen(|s: &mut Launcher, _has_visible: bool, tx: &mut rune::Tx| s.on_reopen(tx));
        let handle = app.handle();
        let main_window = Arc::new(std::sync::Mutex::new(None));
        let main_window_slot = main_window.clone();
        let app = app.on_ready(move |window| {
            window.set_resize_anchor(rune::ResizeAnchor::TopLeft);
            #[cfg(windows)]
            let _ = window.with_raw_handle(|handle| {
                if let rune::raw_window_handle::RawWindowHandle::Win32(win32) = handle.as_raw() {
                    let _ =
                        ansa_platform_windows::window::focus_own_window(win32.hwnd.get() as u64);
                }
            });
            window.focus();
            if let Ok(mut slot) = main_window_slot.lock() {
                *slot = Some(window.clone());
            }
        });
        let launch_args = app::LaunchArgs::from_env();
        let app = app.init(move || Launcher::new(handle.clone(), launch_args, main_window.clone()));
        let app = app
            .window_options(app::main_window_options(args.glass, args.demo))
            .on_key_capture(crate::input::key_capture)
            .on_focus(|s: &mut Launcher, focused: bool, _tx: &mut rune::Tx| {
                if !focused
                    && !s.demo
                    && !s.settings_open
                    && !s.suppress_focus_dismiss
                    && !s.fixture_run()
                {
                    s.dismiss(false);
                }
            })
            .on_close_request(|s: &mut Launcher, tx: &mut rune::Tx| {
                if s.settings_open || s.demo || s.fixture_run() {
                    CloseResponse::Defer
                } else {
                    s.dismiss(false);
                    tx.quit();
                    CloseResponse::Close
                }
            });
        vec![
            rune::WindowSpec::from_app("launcher", app)
                .centered()
                .into(),
        ] as Vec<rune::AnyWindowSpec>
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{about_text, release_version};

    #[test]
    fn the_release_version_is_a_semantic_version() {
        let version = release_version();
        assert!(!version.is_empty());
        assert!(version.starts_with(|c: char| c.is_ascii_digit()));
        assert!(!version.contains(char::is_whitespace));
        let core = version.split(['-', '+']).next().unwrap_or(version);
        assert_eq!(core.matches('.').count(), 2);
        for part in core.split('.') {
            assert!(part.parse::<u32>().is_ok());
        }
    }

    #[test]
    fn the_about_surface_reports_the_real_version_and_repository() {
        let text = about_text();
        assert!(text.starts_with(&format!("ansa {}", release_version())));
        assert!(text.contains("https://github.com/ansalabs/ansa"));
        assert!(text.contains("Apache-2.0"));
        assert!(text.contains("Windows, macOS and Linux"));
        assert!(!text.contains("launcher for Windows."));
        assert!(!text.contains("Foundation prototype"));
    }

    #[test]
    fn app_icon_resource_follows_channel_and_appearance() {
        use super::app_icon_resource;

        assert_eq!(app_icon_resource("0.1.0-alpha.1", true, false), 3);
        assert_eq!(app_icon_resource("0.1.0-alpha.1", true, true), 3);
        assert_eq!(app_icon_resource("0.1.0-alpha.1", false, false), 4);
        assert_eq!(app_icon_resource("0.1.0", false, false), 1);
        assert_eq!(app_icon_resource("0.1.0", false, true), 2);
    }
}
