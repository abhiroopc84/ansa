//! Placeholder data for the `--demo` launcher mode.
//!
//! Demo mode opens an isolated profile under `<data dir>/demo`, resets it on
//! every launch, and seeds deterministic placeholder records so every surface
//! has something to show. It never reads or writes the real profile.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ansa_alpha::{DailyDriver, ScriptService, SnippetService};
use ansa_clipboard::{CapturePolicy, ClipboardSnapshot, SourceApp, SourceConfidence};
use ansa_onboarding::{JsonFileStore, Onboarding};
use ansa_platform_api::AppEntry;
use ansa_platform_api::window::{WindowBounds, WindowInfo, WindowState};
use ansa_storage::{
    LauncherHistory, LauncherPreferences, LauncherUse, SettingKey, SettingValue, WindowMode,
};

use crate::link_preview::PreviewImage;
use crate::views::clipboard::{LinkPreview, LinkPreviewStatus};

pub const APP_OPENCODE: &str = "app:opencode-rune";
pub const APP_HELIUM: &str = "app:helium";
pub const APP_HERMES: &str = "app:hermes";
pub const APP_VALORANT: &str = "app:valorant";

pub const FAVORITE_APP_IDS: [&str; 4] = [APP_OPENCODE, APP_HELIUM, APP_HERMES, APP_VALORANT];

pub const DEMO_TEXT: &str = "Demo note: ansa keeps clipboard history, snippets and scripts local.";
pub const DEMO_LINK_URL: &str = "https://example.com/ansa-demo";

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn normalize_app_title(title: &str) -> String {
    title
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

/// Base placeholder entries before real installed-app metadata is overlaid.
fn base_app_entries() -> Vec<AppEntry> {
    vec![
        AppEntry::new(
            APP_OPENCODE,
            "Opencode (Rune)",
            r"C:\Users\Demo\AppData\Local\Programs\Opencode\opencode-rune.exe",
        ),
        AppEntry::new(APP_HELIUM, "helium", r"C:\Program Files\Helium\helium.exe"),
        AppEntry::new(APP_HERMES, "hermes", r"C:\Program Files\Hermes\hermes.exe"),
        AppEntry::new(
            APP_VALORANT,
            "valorant",
            r"C:\Riot Games\VALORANT\live\VALORANT.exe",
        ),
        AppEntry::new("app:notepad", "Notepad", r"C:\Windows\System32\notepad.exe"),
        AppEntry::new(
            "app:calculator",
            "Calculator",
            r"C:\Windows\System32\calc.exe",
        ),
        AppEntry::new(
            "app:spotify",
            "Spotify",
            r"C:\Program Files\Spotify\Spotify.exe",
        ),
        AppEntry::new("app:explorer", "File Explorer", r"C:\Windows\explorer.exe"),
    ]
}

/// Demo application entries shown on Home, Search and Settings.
///
/// When a matching application is installed on this machine, its real icon
/// source and metadata are reused (while keeping the stable demo identity and
/// title) so the demo shows the actual application icons. Displayed paths are
/// always deterministic demo URIs, never the local machine's real paths.
pub fn app_entries() -> Vec<AppEntry> {
    let discovered = ansa_platform_api::discover_applications().unwrap_or_default();
    let mut apps = base_app_entries();
    for app in &mut apps {
        let key = normalize_app_title(&app.title);
        let Some(real) = discovered
            .iter()
            .find(|entry| entry.broken.is_none() && normalize_app_title(&entry.title) == key)
        else {
            continue;
        };
        let id = app.id.clone();
        let title = app.title.clone();
        *app = real.clone();
        app.id = id;
        app.title = title;
        app.broken = None;
    }
    for app in &mut apps {
        let slug = app.id.strip_prefix("app:").unwrap_or(app.id.as_str());
        app.path = format!("demo://apps/{slug}");
        app.target = None;
        app.arguments = None;
        app.working_directory = None;
        app.selection = 0;
    }
    apps
}

/// Placeholder open windows for the Windows surface.
pub fn windows() -> Vec<WindowInfo> {
    vec![
        WindowInfo::new(
            101,
            "ansa — Opencode (Rune)",
            "opencode-rune",
            4100,
            WindowBounds::new(120, 90, 1280, 800),
            true,
            Some(0),
            WindowState::Normal,
        ),
        WindowInfo::new(
            102,
            "Docs — helium",
            "helium",
            4201,
            WindowBounds::new(80, 60, 1440, 900),
            false,
            Some(0),
            WindowState::Maximized,
        ),
        WindowInfo::new(
            103,
            "Inbox — hermes",
            "hermes",
            4302,
            WindowBounds::new(160, 120, 1100, 760),
            false,
            Some(1),
            WindowState::Normal,
        ),
        WindowInfo::new(
            104,
            "valorant",
            "VALORANT",
            4403,
            WindowBounds::new(0, 0, 1920, 1080),
            false,
            Some(0),
            WindowState::Fullscreen,
        ),
        WindowInfo::new(
            105,
            "Meeting notes — Notepad",
            "Notepad",
            4504,
            WindowBounds::new(260, 180, 720, 520),
            false,
            Some(1),
            WindowState::Minimized,
        ),
        WindowInfo::new(
            106,
            "Terminal",
            "Windows Terminal",
            4605,
            WindowBounds::new(60, 40, 1000, 640),
            false,
            Some(0),
            WindowState::Normal,
        ),
    ]
}

/// Pairs consumed by `WindowMode::replace_fixture`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn window_fixtures() -> Vec<(WindowInfo, Option<String>)> {
    windows().into_iter().map(|info| (info, None)).collect()
}

/// Deterministic placeholder image used for the demo clipboard image and link
/// preview banner.
pub fn placeholder_png() -> (Vec<u8>, u32, u32) {
    use std::sync::OnceLock;
    static PNG: OnceLock<(Vec<u8>, u32, u32)> = OnceLock::new();
    PNG.get_or_init(|| {
        let (width, height) = (640_u32, 400_u32);
        let mut image = image::RgbaImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let tx = x as f32 / width as f32;
                let ty = y as f32 / height as f32;
                let r = (38.0 + 128.0 * tx + 34.0 * (1.0 - ty)).min(255.0) as u8;
                let g = (56.0 + 82.0 * (1.0 - ty) + 52.0 * tx).min(255.0) as u8;
                let b = (136.0 + 84.0 * ty + 22.0 * tx).min(255.0) as u8;
                let mut pixel = [r, g, b, 255];
                let in_header = (36..604).contains(&x) && (34..118).contains(&y);
                let in_left_card = (36..378).contains(&x) && (148..364).contains(&y);
                let in_right_card = (398..604).contains(&x) && (148..364).contains(&y);
                if in_header || in_left_card || in_right_card {
                    pixel[0] = r.saturating_add(26);
                    pixel[1] = g.saturating_add(26);
                    pixel[2] = b.saturating_add(26);
                }
                if in_header && (64..220).contains(&x) && (68..84).contains(&y) {
                    pixel = [245, 245, 250, 255];
                }
                if in_left_card && (62..340).contains(&x) && (190..202).contains(&y) {
                    pixel = [228, 230, 245, 255];
                }
                if in_right_card && (424..572).contains(&x) && (178..300).contains(&y) {
                    pixel = [176, 156, 246, 255];
                }
                image.put_pixel(x, y, image::Rgba(pixel));
            }
        }
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(image)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::Png,
            )
            .expect("encode demo placeholder PNG");
        (bytes, width, height)
    })
    .clone()
}

/// Cached link metadata for the demo link entry (no network request is made).
pub fn link_previews() -> Vec<(String, LinkPreview)> {
    let (png, width, height) = placeholder_png();
    vec![(
        DEMO_LINK_URL.to_owned(),
        LinkPreview {
            title: Some("ansa — demo link".to_owned()),
            description: Some("Placeholder link preview for demo mode.".to_owned()),
            site_name: Some("example.com".to_owned()),
            image: Some(PreviewImage { png, width, height }),
            favicon: None,
            status: LinkPreviewStatus::Ready,
        },
    )]
}

fn source(name: &str) -> Option<SourceApp> {
    SourceApp::new(name)
}

/// Resets the isolated demo profile, opens it and seeds every placeholder
/// surface.
pub fn open_profile(dir: &Path) -> Result<DailyDriver, String> {
    if dir.exists() {
        std::fs::remove_dir_all(dir)
            .map_err(|error| format!("could not reset {}: {error}", dir.display()))?;
    }
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let driver = DailyDriver::open(dir).map_err(|error| error.to_string())?;
    seed(&driver)?;
    Ok(driver)
}

fn seed(driver: &DailyDriver) -> Result<(), String> {
    let now = unix_now();
    seed_settings(driver, now)?;
    seed_onboarding(driver)?;
    seed_snippets(driver, now)?;
    seed_scripts(driver, now)?;
    seed_clipboard(driver, now)?;
    Ok(())
}

fn seed_settings(driver: &DailyDriver, now: u64) -> Result<(), String> {
    let preferences = LauncherPreferences {
        window_mode: WindowMode::Expanded,
        compact_favorites: false,
        expand_on_navigation: true,
        show_favorites: true,
        show_suggestions: true,
        show_commands: true,
        show_active_runs: true,
        learn_usage: true,
        bare_win: false,
        quick_bar: true,
        quick_bar_clipboard: true,
        quick_bar_calculator: true,
        quick_bar_snippets: true,
        quick_bar_scripts: true,
        quick_bar_windows: true,
        ..Default::default()
    };
    driver
        .set_setting(
            SettingKey::LauncherPreferences,
            &SettingValue::LauncherPreferences(preferences),
            None,
        )
        .map_err(|error| error.to_string())?;

    let hour = now / 3600;
    let mut usage = BTreeMap::new();
    for (id, count, ago) in [
        ("app:spotify", 14_u32, 1_u64),
        ("app:notepad", 9, 2),
        ("clipboard:manage", 6, 1),
        ("snippet:manage", 4, 3),
        ("window:manage", 3, 4),
        ("script:manage", 2, 5),
    ] {
        usage.insert(
            id.to_owned(),
            LauncherUse {
                count,
                last_used_hour: hour.saturating_sub(ago),
            },
        );
    }
    let history = LauncherHistory {
        favorites: FAVORITE_APP_IDS.iter().map(|id| (*id).to_owned()).collect(),
        usage,
        ..Default::default()
    };
    driver
        .set_setting(
            SettingKey::LauncherHistory,
            &SettingValue::LauncherHistory(history),
            None,
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn seed_onboarding(driver: &DailyDriver) -> Result<(), String> {
    let mut onboarding = Onboarding::fresh(JsonFileStore::new(driver.onboarding_path()));
    onboarding.next().map_err(|error| error.to_string())?;
    onboarding.skip().map_err(|error| error.to_string())?;
    onboarding.skip().map_err(|error| error.to_string())?;
    onboarding.next().map_err(|error| error.to_string())?;
    onboarding.complete().map_err(|error| error.to_string())?;
    Ok(())
}

fn seed_snippets(driver: &DailyDriver, now: u64) -> Result<(), String> {
    let mut service = SnippetService::load(driver).map_err(|error| error.to_string())?;
    let snippets: [(&str, &str, &str, [&str; 2]); 4] = [
        (
            "Demo - Greeting",
            "greet",
            "Hi there,\n\nThanks for trying ansa's demo mode. This is placeholder snippet content.\n\nBest,\nThe ansa demo team",
            ["demo", "email"],
        ),
        (
            "Demo - Standup notes",
            "standup",
            "## Standup — {date}\n\n- Yesterday: shipped the demo mode\n- Today: exploring snippets\n- Blockers: none",
            ["demo", "work"],
        ),
        (
            "Demo - Support reply",
            "support",
            "Hi,\n\nThanks for reaching out. We have logged your request and will reply within one business day.\n\n— Support",
            ["demo", "support"],
        ),
        (
            "Demo - Release checklist",
            "release",
            "- [ ] Run the test suite\n- [ ] Update the changelog\n- [ ] Tag the release\n- [ ] Publish the notes",
            ["demo", "checklist"],
        ),
    ];
    for (offset, (name, keyword, body, tags)) in snippets.into_iter().enumerate() {
        service
            .create(
                driver,
                name,
                Some(keyword.to_owned()),
                body,
                tags,
                now.saturating_sub(offset as u64 * 60),
            )
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn seed_scripts(driver: &DailyDriver, now: u64) -> Result<(), String> {
    let mut service = ScriptService::load(driver).map_err(|error| error.to_string())?;
    service
        .create_with(
            driver,
            "Demo - Deploy preview",
            Some("deploy".to_owned()),
            "pwsh.exe",
            vec![
                "-NoProfile".to_owned(),
                "-File".to_owned(),
                r"scripts\demo-deploy.ps1".to_owned(),
            ],
            Some(PathBuf::from(r"C:\Demo\ansa")),
            "Placeholder deployment script for the demo profile. Runs are simulated in demo mode.",
            now.saturating_sub(240),
        )
        .map_err(|error| error.to_string())?;
    service
        .create_with(
            driver,
            "Demo - Build report",
            Some("report".to_owned()),
            "python.exe",
            vec![r"scripts\demo_report.py".to_owned(), "--fast".to_owned()],
            Some(PathBuf::from(r"C:\Demo\ansa")),
            "Placeholder report generator with sample arguments.",
            now.saturating_sub(180),
        )
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn seed_clipboard(driver: &DailyDriver, now: u64) -> Result<(), String> {
    let mut clipboard = driver
        .open_clipboard(CapturePolicy::default())
        .map_err(|error| error.to_string())?;

    let mut files = ClipboardSnapshot::file_list(
        1,
        vec![
            r"C:\Demo\workspace\notes.md".to_owned(),
            r"C:\Demo\workspace\roadmap.txt".to_owned(),
        ],
    );
    if let Some(app) = source("Explorer") {
        files = files.with_source(app, SourceConfidence::Probable);
    }
    clipboard
        .capture_snapshot(files, now.saturating_sub(300))
        .map_err(|error| error.to_string())?;

    let mut text = ClipboardSnapshot::text(2, DEMO_TEXT);
    if let Some(app) = source("Notepad") {
        text = text.with_source(app, SourceConfidence::Probable);
    }
    clipboard
        .capture_snapshot(text, now.saturating_sub(240))
        .map_err(|error| error.to_string())?;

    let mut link = ClipboardSnapshot::text(3, format!("{DEMO_LINK_URL}\nansa demo link"));
    if let Some(app) = source("Helium") {
        link = link.with_source(app, SourceConfidence::Probable);
    }
    clipboard
        .capture_snapshot(link, now.saturating_sub(180))
        .map_err(|error| error.to_string())?;

    let (png, width, height) = placeholder_png();
    let mut snapshot = ClipboardSnapshot::image_data(4, png, width, height);
    if let Some(app) = source("SnippingTool") {
        snapshot = snapshot.with_source(app, SourceConfidence::Probable);
    }
    clipboard
        .capture_snapshot(snapshot, now.saturating_sub(60))
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_exist_in_the_demo_catalog_in_order() {
        let apps = base_app_entries();
        for id in FAVORITE_APP_IDS {
            assert!(
                apps.iter().any(|app| app.id == id),
                "favorite {id} must exist in the demo app catalog"
            );
        }
        let titles: Vec<_> = FAVORITE_APP_IDS
            .iter()
            .map(|id| {
                apps.iter()
                    .find(|app| app.id == *id)
                    .map(|app| app.title.as_str())
                    .expect("favorite title")
            })
            .collect();
        assert_eq!(titles, ["Opencode (Rune)", "helium", "hermes", "valorant"]);
    }

    #[test]
    fn demo_app_paths_are_placeholders_not_machine_paths() {
        for app in app_entries() {
            assert!(
                app.path.starts_with("demo://apps/"),
                "demo app {} leaked path {}",
                app.id,
                app.path
            );
            assert!(app.target.is_none());
            assert!(app.working_directory.is_none());
        }
    }

    #[test]
    fn placeholder_png_is_a_valid_image() {
        let (png, width, height) = placeholder_png();
        assert_eq!((width, height), (640, 400));
        let decoded = image::load_from_memory(&png).expect("demo PNG decodes");
        assert_eq!((decoded.width(), decoded.height()), (width, height));
    }
}
