//! Clipboard capture, filtering, sealed history and checked insertion.
//!
//! # What this crate does
//!
//! * [`read_clipboard_snapshot`] reads bounded text, file lists, exclusion
//!   markers and best-effort source attribution on supported native desktops
//!   without writing to the clipboard.
//! * [`filter::evaluate`] rejects excluded, sensitive, oversized, truncated and
//!   gated content **before** any sealing, metadata write or preview entry. The
//!   Windows marker set includes `ExcludeClipboardContentFromMonitorProcessing`,
//!   `CanIncludeInClipboardHistory`, `CanUploadToCloudClipboard` and
//!   `Clipboard Viewer Ignore`.
//! * [`store::ClipboardStore`] seals accepted payloads with `ansa-vault`
//!   and persists only sealed envelopes plus bounded, non-sensitive
//!   metadata. Quotas are deterministic and pinned items survive eviction. A
//!   per-store manifest and non-blocking cross-process lock prevent two
//!   instances from losing captures or deleting each other's fresh payloads.
//!   Pre-namespace stores are migrated explicitly on open; if that migration is
//!   not safe, opening fails with [`ClipboardError::LegacyLayout`] rather than
//!   presenting undecryptable items.
//! * [`service::ClipboardService`] is the application-facing facade: it owns a
//!   store, polls captures, serves bounded deterministic search and routes
//!   copy/insertion through the shared [`PasteTarget`] transaction. Short
//!   queries inspect at most [`service::MAX_SEARCH_INSPECTED`] rows; queries of
//!   [`service::MIN_INDEX_QUERY_CHARS`] or more search the bounded decrypted
//!   in-memory index (up to [`service::MAX_INDEX_CACHE_ENTRIES`] entries / 8M
//!   characters, decrypting each entry at most once). It returns no matches
//!   while locked or in private mode and never runs on a render path.
//! * [`insertion::execute_insertion`] copies first and attempts an automatic
//!   paste only when explicitly enabled, the target still matches and the
//!   clipboard is still ours. Missing destination evidence is reported as
//!   `Unverified`, never as `Inserted`.
//!
//! # What this crate does not do
//!
//! * There is no plaintext persistence, plaintext fallback, WAL or log of
//!   clipboard content. [`store::MemorySealBackend`] is a hidden test double
//!   that performs no encryption and is never selected by the production
//!   constructor.
//! * Image capture depends on the platform adapter; offers the active adapter
//!   cannot decode are reported as unsupported with no pixels stored.
//! * Capture is pull-only: a host must call [`ClipboardService::poll`] (or
//!   [`ClipboardStore::capture_current`]) and forward OS lock events to the
//!   store. There is no background listener, but shell-owned writes can be
//!   suppressed with [`ClipboardService::expect_replayed_content`].
//! * Pause and private mode are session flags, not persisted settings. The
//!   caller must restore them and the capture policy after reopening a store.
//! * The checked transaction lives here. Native hosts live in
//!   `ansa-platform-api`/`ansa-platform-windows`: the Windows host writes
//!   `CF_UNICODETEXT` plus file lists (`CF_HDROP`) and images when an owned
//!   launcher window is available, observes the target and can inject
//!   `Ctrl+V`. macOS writes through the native pasteboard and sends Cmd+V via
//!   System Events; Linux X11 writes through the clipboard owner and injects
//!   Ctrl+V via XTest (Wayland reports a copy fallback). No host fabricates
//!   destination evidence: `observe_insertion` returns `Unavailable`, so
//!   automatic insertion is reported as `Unverified`, never `Inserted`.
//!   Copy-only is the only outcome that can be fully proven.
//! * DPAPI is user-bound, not passphrase-bound, and the macOS Keychain/Linux
//!   Secret Service key is likewise available according to OS/provider policy.
//!   [`store::ClipboardStore::lock`] is a session gate and a preview-cache wipe,
//!   not cryptographic re-authentication or protection from another process the
//!   OS/provider allows to read the key.
//!
//! # Filtering order
//!
//! Lock/pause/private-mode gate, native exclusion markers, configured
//! format/MIME/app exclusions, size and truncation bounds, then content-based
//! sensitive detection. App attribution is never the only filter because it can
//! be missing or wrong.
//!
//! # Example
//!
//! ```no_run
//! use ansa_clipboard::{CapturePolicy, ClipboardStore};
//! use ansa_vault::Vault;
//!
//! let Ok(vault) = Vault::open("vault") else {
//!     return;
//! };
//! let Ok(mut store) = ClipboardStore::open("history", CapturePolicy::default(), vault) else {
//!     return;
//! };
//! let _ = store.capture_current(0);
//! ```

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(missing_debug_implementations)]

mod classify;
mod content;
mod error;
mod files;
mod filter;
mod insertion;
#[cfg(target_os = "linux")]
mod linux;
mod lock;
#[cfg(target_os = "macos")]
mod macos;
mod model;
mod native;
mod ocr;
mod sequential;
mod service;
mod store;
mod terminal;
mod windows;

pub use classify::{
    ClassificationSummary, ClipboardFilter, ContentClassification, EmailMatch, LinkMatch,
    RgbaColor, classify_content, classify_text, extract_emails, extract_links, parse_color,
    valid_email,
};
pub use content::{ClipboardContent, ImageEncoding};
pub use error::ClipboardError;
pub use files::{
    FileAvailability, MAX_CLIPBOARD_FILES, PathStyle, check_file_limit, file_format,
    format_paths_for_text_paste, inspect_files, is_pdf_path, missing_files_message,
    paths_for_text_paste, pdf_paths,
};
pub use filter::{
    CaptureGate, CaptureRejection, ClipboardSnapshot, ExclusionMarkers, FilterOutcome,
    SnapshotContent, evaluate, is_sensitive_text,
};
pub use insertion::{
    ClipboardOwner, FocusOutcome, HostFailure, InsertionConfig, InsertionEvidence, InsertionHost,
    InsertionOutcome, InsertionPolicy, InsertionTarget, ObservedTarget, PasteAttempt, PasteTarget,
    TargetIssue, TargetPermission, TransactionPaste, execute_insertion,
};
pub use model::{
    ABSOLUTE_MAX_BYTES, ABSOLUTE_MAX_ITEM_BYTES, ABSOLUTE_MAX_ITEMS, CapturePolicy,
    ClipboardFormat, ClipboardHistory, ClipboardItem, DEFAULT_MAX_AGE_SECS, DEFAULT_MAX_BYTES,
    DEFAULT_MAX_ITEM_BYTES, DEFAULT_MAX_ITEMS, HistoryError, InsertedItems, ItemDraft, ItemSummary,
    MAX_EDIT_TEXT_CHARS, MAX_POLICY_ENTRIES, MAX_POLICY_ENTRY_CHARS, MAX_SOURCE_APP_CHARS,
    SourceApp, SourceConfidence,
};
pub use native::{
    CaptureCapabilities, CaptureSupport, ClipboardTransport, clipboard_capture_capabilities,
    read_clipboard_snapshot,
};
pub use ocr::{
    LocalOcrBackend, MAX_OCR_BYTES, MAX_OCR_PAGES, OcrAvailability, OcrBackend, OcrError, OcrInput,
    OcrJob, OcrOutput, OcrQueue, OcrStatus, PdfExtraction, extract_pdf_text, local_ocr_available,
    ocr_availability, process_ocr_job,
};
pub use sequential::{MAX_SEQUENCE_ITEMS, SEQUENTIAL_TIMEOUT_SECS, SequentialPaste, history_order};
pub use service::{
    ClipboardMatch, ClipboardService, MAX_INDEX_CACHE_CHARS, MAX_INDEX_CACHE_ENTRIES,
    MAX_SEARCH_DECRYPTED, MAX_SEARCH_INSPECTED, MAX_SEARCH_QUERY_CHARS, MAX_SEARCH_RESULTS,
    MIN_INDEX_QUERY_CHARS, SEARCH_INDEX_CHARS, SEARCH_PREVIEW_CHARS, SERVICE_PREVIEW_CHARS,
};
#[doc(hidden)]
pub use store::MemorySealBackend;
pub use store::{
    CaptureRecord, CaptureReport, ClipboardStore, DecryptedItem, NativeCaptureRequest, SealBackend,
    StoreState, VaultBackend,
};
pub use terminal::{
    KNOWN_TERMINALS, TERMINAL_IMAGE_MAX_AGE_SECS, TerminalImageFile, cleanup_clipboard_temp_files,
    cleanup_stale_terminal_images, is_terminal_application, is_terminal_destination,
    prepare_terminal_image,
};
#[cfg(windows)]
pub use windows::{
    ClipboardWatcher, clipboard_source_icon, foreground_is_snipping_tool, is_snipping_tool_source,
    snipping_tool_source, write_clipboard_files, write_clipboard_image, write_clipboard_text,
};

/// Replay a supported history representation through the current native clipboard.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn write_clipboard_content(content: &ClipboardContent) -> Result<(), ClipboardError> {
    #[cfg(target_os = "macos")]
    return macos::write(content);
    #[cfg(target_os = "linux")]
    return linux::write(content);
}

/// Publish a selection and return its verified X11 owning window for
/// checked paste dispatch. The ID is scoped to the current X server.
#[cfg(target_os = "linux")]
pub fn write_x11_clipboard_for_paste(
    content: &ClipboardContent,
    target: u32,
) -> Result<X11PasteSelection, ClipboardError> {
    linux::write_x11(content, target)
}

#[cfg(target_os = "linux")]
#[derive(Debug)]
pub struct X11PasteSelection {
    owner: u32,
    dispatched: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(target_os = "linux")]
impl X11PasteSelection {
    pub fn owner(&self) -> u32 {
        self.owner
    }

    /// Enable restoration after the destination requests the snippet.
    /// Call while the X server is still fenced for checked paste dispatch.
    pub fn mark_dispatched(&self) {
        self.dispatched
            .store(true, std::sync::atomic::Ordering::Release);
    }
}
pub use windows::{
    MAX_FILES, MAX_HDROP_UNITS, MAX_OPEN_ATTEMPTS, MAX_PATH_UNITS, MAX_TEXT_BYTES,
    OPEN_RETRY_DELAY_MS,
};
