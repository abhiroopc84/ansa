//! File-entry inspection and text-field path formatting.

use crate::model::ClipboardFormat;

/// Maximum number of files represented by one history entry.
///
/// The native capture adapters enforce this limit and report a truncated offer
/// instead of silently dropping entries; the filter then rejects the truncated
/// selection with visible feedback.
pub const MAX_CLIPBOARD_FILES: usize = 1024;

/// Native path separator convention for path text insertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathStyle {
    /// Backslash separators (`C:\Users\...`).
    Windows,
    /// Forward-slash separators (`/Users/...`).
    Unix,
}

impl PathStyle {
    /// The host operating system's native convention.
    #[must_use]
    pub const fn native() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// Availability metadata for one path in a file-list entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileAvailability {
    /// Original stored path.
    pub path: String,
    /// Whether the path currently exists.
    pub exists: bool,
    /// Whether it exists and is a directory.
    pub is_directory: bool,
}

/// Inspect a file list without changing its stored order or truncating it.
#[must_use]
pub fn inspect_files(paths: &[String]) -> Vec<FileAvailability> {
    paths
        .iter()
        .map(|path| match std::fs::metadata(path) {
            Ok(metadata) => FileAvailability {
                path: path.clone(),
                exists: true,
                is_directory: metadata.is_dir(),
            },
            Err(_) => FileAvailability {
                path: path.clone(),
                exists: false,
                is_directory: false,
            },
        })
        .collect()
}

/// A user-facing message naming unavailable files, if any.
#[must_use]
pub fn missing_files_message(paths: &[String]) -> Option<String> {
    let missing: Vec<&String> = paths
        .iter()
        .filter(|path| std::fs::metadata(path.as_str()).is_err())
        .collect();
    if missing.is_empty() {
        return None;
    }
    let first = missing[0];
    if missing.len() == 1 {
        return Some(format!("File is no longer available: {first}"));
    }
    Some(format!(
        "{} files are no longer available (including {first})",
        missing.len()
    ))
}

/// Format a file list for pasting into a text field.
///
/// Paths are separated by newlines, preserve Unicode and spaces, and use the
/// destination OS separator. The stored entry is never modified.
#[must_use]
pub fn format_paths_for_text_paste(paths: &[String], style: PathStyle) -> String {
    paths
        .iter()
        .map(|path| match style {
            PathStyle::Windows => path.replace('/', "\\"),
            PathStyle::Unix => path.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Validate that a file list fits the documented count limit.
///
/// Returns `Err` rather than truncating so callers can report the real count.
pub fn check_file_limit(count: usize) -> Result<(), usize> {
    if count > MAX_CLIPBOARD_FILES {
        Err(count)
    } else {
        Ok(())
    }
}

/// Resolve decrypted content to pastable file paths when it is a file list.
#[must_use]
pub fn paths_for_text_paste(content: &crate::ClipboardContent, style: PathStyle) -> Option<String> {
    match content {
        crate::ClipboardContent::FileList(paths) => Some(format_paths_for_text_paste(paths, style)),
        crate::ClipboardContent::Text(_) | crate::ClipboardContent::Image { .. } => None,
    }
}

/// Whether a path names a PDF document (case-insensitive extension).
#[must_use]
pub fn is_pdf_path(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
}

/// PDF paths inside a file-list entry.
#[must_use]
pub fn pdf_paths(paths: &[String]) -> Vec<&String> {
    paths.iter().filter(|path| is_pdf_path(path)).collect()
}

/// Content classification bucket helper for a file-list item.
#[must_use]
pub const fn file_format() -> ClipboardFormat {
    ClipboardFormat::FileList
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_keep_unicode_and_spaces() {
        let paths = vec![
            "C:\\Users\\Ana María\\My Notes.txt".to_owned(),
            "C:/Work/ünïcode file.pdf".to_owned(),
        ];
        let windows = format_paths_for_text_paste(&paths, PathStyle::Windows);
        assert_eq!(
            windows,
            "C:\\Users\\Ana María\\My Notes.txt\nC:\\Work\\ünïcode file.pdf"
        );
        let unix = format_paths_for_text_paste(&paths, PathStyle::Unix);
        assert_eq!(unix, paths.join("\n"));
        // Original content is unchanged.
        assert_eq!(paths[1], "C:/Work/ünïcode file.pdf");
    }

    #[test]
    fn missing_files_are_identified_without_losing_the_entry() {
        let temp = tempfile::tempdir().expect("tempdir");
        let present = temp.path().join("present.txt");
        std::fs::write(&present, b"x").expect("write");
        let missing = temp.path().join("gone notes.txt");
        let paths = vec![
            present.to_string_lossy().into_owned(),
            missing.to_string_lossy().into_owned(),
        ];
        let inspected = inspect_files(&paths);
        assert!(inspected[0].exists);
        assert!(!inspected[1].exists);
        let message = missing_files_message(&paths).expect("missing message");
        assert!(message.contains("gone notes.txt"));
        assert_eq!(paths.len(), 2, "entry paths are preserved");
    }

    #[test]
    fn file_limit_reports_instead_of_truncating() {
        assert!(check_file_limit(MAX_CLIPBOARD_FILES).is_ok());
        assert_eq!(
            check_file_limit(MAX_CLIPBOARD_FILES + 1),
            Err(MAX_CLIPBOARD_FILES + 1)
        );
    }

    #[test]
    fn pdf_detection_is_case_insensitive() {
        assert!(is_pdf_path("C:\\Docs\\Report.PDF"));
        assert!(!is_pdf_path("C:\\Docs\\Report.pdf.txt"));
        assert_eq!(
            pdf_paths(&["a.pdf".into(), "b.txt".into(), "C.PDF".into()]).len(),
            2
        );
    }
}
