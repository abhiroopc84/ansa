//! Terminal destination detection and image-to-path conversion.

use std::path::PathBuf;

use crate::{ClipboardContent, ClipboardError};

/// Well-known terminal application identifiers (executables, bundle IDs,
/// desktop app IDs) across Windows, macOS and Linux.
pub const KNOWN_TERMINALS: &[&str] = &[
    "windowsterminal",
    "wt",
    "openconsole",
    "conhost",
    "cmd",
    "powershell",
    "pwsh",
    "mintty",
    "terminal",
    "iterm",
    "iterm2",
    "com.apple.terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "dev.warp.warp-stable",
    "net.kovidgoyal.kitty",
    "org.wezfurlong.wezterm",
    "alacritty",
    "org.alacritty",
    "wezterm",
    "wezterm-gui",
    "kitty",
    "ghostty",
    "warp",
    "gnome-terminal",
    "org.gnome.terminal",
    "org.gnome.console",
    "kgx",
    "konsole",
    "org.kde.konsole",
    "xterm",
    "uxterm",
    "urxvt",
    "rxvt",
    "foot",
    "footclient",
    "tilix",
    "com.gexperts.tilix",
    "terminator",
    "xfce4-terminal",
    "org.xfce.terminal",
    "lxterminal",
    "qterminal",
    "st",
    "termius",
    "hyper",
    "tabby",
    "waveterm",
];

/// Whether an application/process identifier looks like a terminal emulator.
///
/// Normalization strips paths, executable extensions and case. Matching uses
/// exact identifiers plus the well-known Windows `WindowsTerminal`/`OpenConsole`
/// families; it does not rely on window titles or display names alone.
#[must_use]
pub fn is_terminal_application(identifier: &str) -> bool {
    let normalized = normalize_app_id(identifier);
    if normalized.is_empty() {
        return false;
    }
    KNOWN_TERMINALS
        .iter()
        .any(|terminal| normalized == normalize_app_id(terminal))
        || normalized.contains("windowsterminal")
        || normalized.contains("wezterm")
        || normalized.contains("ghostty")
}

/// Check terminal identity using both stable identifier and optional display
/// name (for platforms whose app ID is unavailable).
#[must_use]
pub fn is_terminal_destination(identifier: Option<&str>, display_name: Option<&str>) -> bool {
    identifier.is_some_and(is_terminal_application)
        || display_name.is_some_and(is_terminal_application)
}

fn normalize_app_id(identifier: &str) -> String {
    let trimmed = identifier.trim().trim_matches('"');
    let filename = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    let lower: String = filename
        .to_ascii_lowercase()
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .collect();
    lower
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".app"))
        .unwrap_or(&lower)
        .to_owned()
}

/// Temp-image directory name under the user's temp dir.
const TERMINAL_IMAGE_DIR: &str = "ansa-clipboard-images";
/// Stale temp images older than this are removed opportunistically.
pub const TERMINAL_IMAGE_MAX_AGE_SECS: u64 = 24 * 60 * 60;

/// A saved clipboard image path for terminal insertion.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerminalImageFile {
    /// Absolute path written for pasting.
    pub path: PathBuf,
    /// Number of bytes in the saved image.
    pub bytes: usize,
}

impl TerminalImageFile {
    /// Native path string suitable for inserting into a terminal.
    #[must_use]
    pub fn display_path(&self) -> String {
        self.path.to_string_lossy().into_owned()
    }
}

/// Save a clipboard image to a private temporary file and return its path.
///
/// The original clipboard/stored image is never modified. PNG bytes are kept
/// byte-for-byte; other native encodings are converted to PNG for portability.
pub fn prepare_terminal_image(
    content: &ClipboardContent,
) -> Result<Option<TerminalImageFile>, ClipboardError> {
    let ClipboardContent::Image {
        bytes, encoding, ..
    } = content
    else {
        return Ok(None);
    };
    let (data, extension) = if *encoding == crate::ImageEncoding::Png {
        (bytes.clone(), "png")
    } else {
        let Some(png) = content.to_png_bytes() else {
            return Err(ClipboardError::MalformedPayload {
                reason: "clipboard image could not be encoded for terminal paste",
            });
        };
        (png, "png")
    };
    let directory = std::env::temp_dir().join(TERMINAL_IMAGE_DIR);
    create_private_dir(&directory)?;
    cleanup_stale_terminal_images(&directory, unix_now());
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let path = directory.join(format!(
        "clipboard-{}-{nonce}.{extension}",
        std::process::id()
    ));
    write_private_file(&path, &data)?;
    Ok(Some(TerminalImageFile {
        path,
        bytes: data.len(),
    }))
}

/// Clean stale temporary clipboard image files in the standard temp directory.
pub fn cleanup_clipboard_temp_files() {
    let directory = std::env::temp_dir().join(TERMINAL_IMAGE_DIR);
    cleanup_stale_terminal_images(&directory, unix_now());
}

/// Remove stale temporary clipboard images older than
/// [`TERMINAL_IMAGE_MAX_AGE_SECS`].
pub fn cleanup_stale_terminal_images(directory: &std::path::Path, now: u64) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !name.starts_with("clipboard-") {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |duration| duration.as_secs());
        if now.saturating_sub(modified) > TERMINAL_IMAGE_MAX_AGE_SECS {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn create_private_dir(path: &std::path::Path) -> Result<(), ClipboardError> {
    std::fs::create_dir_all(path).map_err(|_| ClipboardError::CaptureFailed {
        operation: "create clipboard image temp directory",
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

fn write_private_file(path: &std::path::Path, bytes: &[u8]) -> Result<(), ClipboardError> {
    std::fs::write(path, bytes).map_err(|_| ClipboardError::CaptureFailed {
        operation: "write clipboard image temp file",
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_detection_covers_platform_identifiers() {
        for id in [
            "WindowsTerminal.exe",
            "C:\\Windows\\System32\\WindowsTerminal.exe",
            "com.apple.Terminal",
            "iTerm.app",
            "org.gnome.Terminal",
            "konsole",
            "kitty",
            "Alacritty",
            "wezterm-gui.exe",
        ] {
            assert!(is_terminal_application(id), "{id}");
        }
        for id in ["Code.exe", "chrome.exe", "notepad.exe", "Finder", "firefox"] {
            assert!(!is_terminal_application(id), "{id}");
        }
        assert!(is_terminal_destination(
            Some("unknown"),
            Some("Windows Terminal")
        ));
    }

    #[test]
    fn image_is_saved_to_private_temp_path_and_cleaned() {
        let content = ClipboardContent::image(vec![137, 80, 78, 71], 1, 1);
        let saved = prepare_terminal_image(&content)
            .expect("save")
            .expect("image path");
        assert!(saved.path.exists());
        assert_eq!(
            saved.path.extension().and_then(|ext| ext.to_str()),
            Some("png")
        );
        assert_eq!(std::fs::read(&saved.path).unwrap(), vec![137, 80, 78, 71]);
        // Stale cleanup respects age and only touches generated files.
        let dir = saved.path.parent().unwrap();
        let stale = dir.join("clipboard-stale-test.png");
        std::fs::write(&stale, b"x").unwrap();
        let old = std::time::SystemTime::now()
            - std::time::Duration::from_secs(TERMINAL_IMAGE_MAX_AGE_SECS + 100);
        std::fs::File::options()
            .write(true)
            .open(&stale)
            .unwrap()
            .set_modified(old)
            .unwrap();
        cleanup_stale_terminal_images(dir, unix_now());
        assert!(!stale.exists());
        assert!(saved.path.exists(), "fresh image remains usable");
        let _ = std::fs::remove_file(saved.path);
        assert_eq!(
            prepare_terminal_image(&ClipboardContent::text("hello")).unwrap(),
            None
        );
    }
}
