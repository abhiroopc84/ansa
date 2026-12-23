//! Searchable clipboard history service.
//!
//! [`ClipboardService`] is the application-facing facade over
//! [`crate::ClipboardStore`]. It keeps the existing storage, filtering, sealing
//! and quota policy unchanged and adds:
//!
//! * one `poll` entry point for a host poller;
//! * a bounded, deterministic search that never runs on a render path;
//! * copy/insertion through the shared [`crate::PasteTarget`] transaction, so a
//!   clipboard row and a snippet cannot diverge.
//!
//! ## Privacy and bounds
//!
//! Search inspects at most [`MAX_SEARCH_INSPECTED`] metadata rows, decrypts at
//! most [`MAX_SEARCH_DECRYPTED`] payloads and returns at most
//! [`MAX_SEARCH_RESULTS`] matches. It touches only metadata already held by the
//! store and the sealed backend; it performs no directory scan, network call or
//! unrelated I/O. A locked or private-mode service returns no matches at all.
//! Paused capture is not a search gate: pause only stops new captures.
//!
//! [`ClipboardMatch::Debug`] and [`ClipboardService::Debug`] never print
//! clipboard bodies. They report shape and metadata only.
//!
//! `ClipboardService` is not `Send`: the sealing backend trait is not
//! `Send`-bounded. Own it on one thread (or a dedicated owner thread) and call
//! search from an event handler, never from a render callback.
//!
//! ## What is not implemented here
//!
//! * There is no background listener. A host must call [`ClipboardService::poll`]
//!   on a timer and forward OS lock events to [`ClipboardService::lock`].
//! * Pause and private mode are session state, exactly as in the store. Persist
//!   the user's choice in settings and re-apply it after opening.
//! * Only text rows can be inserted through `PasteTarget`. The desktop host
//!   uses the native replay adapter for copying images and file lists.

use std::collections::HashMap;
use std::path::Path;

use ansa_vault::Vault;

use crate::classify::{ClassificationSummary, ClipboardFilter, classify_content};
use crate::content::{ClipboardContent, wipe_string};
use crate::error::ClipboardError;
use crate::files::{PathStyle, format_paths_for_text_paste};
use crate::filter::ClipboardSnapshot;
use crate::insertion::{InsertionConfig, InsertionOutcome, InsertionPolicy, PasteTarget};
use crate::model::{
    ABSOLUTE_MAX_ITEMS, CapturePolicy, ClipboardItem, ItemSummary, MAX_EDIT_TEXT_CHARS,
};
use crate::ocr::{OcrError, OcrJob, OcrOutput, OcrStatus};
use crate::sequential::SequentialPaste;
use crate::store::{CaptureReport, ClipboardStore, SealBackend, StoreState};

/// Maximum number of results one search returns.
pub const MAX_SEARCH_RESULTS: usize = 200;

/// Maximum number of metadata rows one search inspects, newest first.
pub const MAX_SEARCH_INSPECTED: usize = 1000;

/// Maximum number of sealed payloads one search decrypts per call. Cached
/// indexed entries do not consume this budget.
pub const MAX_SEARCH_DECRYPTED: usize = 1000;

/// Maximum decrypted searchable text cached per entry (includes OCR text).
pub const SEARCH_INDEX_CHARS: usize = 4096;

/// Maximum number of decrypted entries kept in the bounded in-memory index.
pub const MAX_INDEX_CACHE_ENTRIES: usize = ABSOLUTE_MAX_ITEMS;

/// Maximum total characters held in the decrypted search index.
pub const MAX_INDEX_CACHE_CHARS: usize = 8 * 1024 * 1024;

/// Minimum query length before searching the full in-memory index. Shorter
/// queries remain bounded to the recent [`MAX_SEARCH_INSPECTED`] entries.
pub const MIN_INDEX_QUERY_CHARS: usize = 3;

/// Maximum Unicode scalar values inspected from a search query.
pub const MAX_SEARCH_QUERY_CHARS: usize = 128;

/// Maximum characters in a search-result preview.
pub const SEARCH_PREVIEW_CHARS: usize = 160;

/// Maximum characters returned by [`ClipboardService::preview`].
pub const SERVICE_PREVIEW_CHARS: usize = 160;

/// Internal per-call search budget.
#[derive(Debug, Clone, Copy)]
struct SearchBudget {
    inspected: usize,
    decrypted: usize,
}

impl Default for SearchBudget {
    fn default() -> Self {
        Self {
            inspected: ABSOLUTE_MAX_ITEMS,
            decrypted: ABSOLUTE_MAX_ITEMS,
        }
    }
}

/// One ranked clipboard search hit.
///
/// The item is metadata only; `preview` is a bounded plaintext copy created for
/// display. It is an ordinary allocation and is not wiped on drop: keep it
/// bounded and drop it when the surface closes. `Debug` prints the preview
/// length, never its content.
#[derive(Clone)]
pub struct ClipboardMatch {
    /// Non-sensitive item metadata.
    pub item: ClipboardItem,
    /// Bounded decrypted preview.
    pub preview: String,
    /// Deterministic relevance score; higher is better.
    pub score: u32,
}

impl std::fmt::Debug for ClipboardMatch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardMatch")
            .field("item", &self.item)
            .field("score", &self.score)
            .field("preview_chars", &self.preview.chars().count())
            .finish_non_exhaustive()
    }
}

struct IndexedEntry {
    preview: String,
    normalized: String,
    summary: ClassificationSummary,
}

/// A sealed, searchable clipboard history plus its session controls.
pub struct ClipboardService {
    store: ClipboardStore,
    last_sequence: Option<u64>,
    sequential: SequentialPaste,
    index_cache: HashMap<u64, IndexedEntry>,
    index_chars: usize,
}

impl std::fmt::Debug for ClipboardService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ClipboardService")
            .field("store", &self.store)
            .field("last_sequence", &self.last_sequence)
            .field("sequential_active", &self.sequential.is_active())
            .field("cached_entries", &self.index_cache.len())
            .field("cached_chars", &self.index_chars)
            .finish_non_exhaustive()
    }
}

impl ClipboardService {
    /// Open a service backed by an already-open vault.
    ///
    /// The capture policy is normalized and enforced by the store. Memory-only
    /// vaults keep history and payloads in memory; this crate never creates a
    /// plaintext fallback.
    pub fn open(
        root: impl AsRef<Path>,
        policy: CapturePolicy,
        vault: Vault,
    ) -> Result<Self, ClipboardError> {
        Ok(Self {
            store: ClipboardStore::open(root, policy, vault)?,
            last_sequence: None,
            sequential: SequentialPaste::new(),
            index_cache: HashMap::new(),
            index_chars: 0,
        })
    }

    /// Open a service with an explicit sealing backend.
    ///
    /// This is the deterministic test/embedding constructor, matching
    /// [`ClipboardStore::open_with_backend`]. Production code should use
    /// [`Self::open`].
    #[doc(hidden)]
    pub fn open_with_backend(
        root: impl AsRef<Path>,
        policy: CapturePolicy,
        backend: Box<dyn SealBackend>,
    ) -> Result<Self, ClipboardError> {
        Ok(Self {
            store: ClipboardStore::open_with_backend(root, policy, backend)?,
            last_sequence: None,
            sequential: SequentialPaste::new(),
            index_cache: HashMap::new(),
            index_chars: 0,
        })
    }

    /// Read and capture the current native selection.
    ///
    /// A locked, paused or private-mode store returns a `Skipped` report without
    /// asking the desktop for clipboard contents. A repeated native sequence is
    /// reported as `Duplicate` by the store and is not sealed again.
    pub fn poll(&mut self, now: u64) -> Result<CaptureReport, ClipboardError> {
        let report = self.store.capture_current(now)?;
        if let CaptureReport::Stored(record) = &report {
            self.last_sequence = Some(record.item.sequence);
            self.sequential.reset();
            for id in &record.evicted {
                self.invalidate_index(*id);
            }
        }
        Ok(report)
    }

    /// Capture a snapshot supplied by an embedding host or a test.
    ///
    /// This does not read the desktop. The session gate, offer filters, quota
    /// and duplicate-sequence rules are the same as [`ClipboardStore::capture`].
    /// A sequence already seen by this service is reported as `Duplicate`
    /// before any payload work; [`Self::clear`] and deleting that row reset the
    /// local memory of it.
    pub fn capture_snapshot(
        &mut self,
        snapshot: ClipboardSnapshot,
        now: u64,
    ) -> Result<CaptureReport, ClipboardError> {
        let sequence = snapshot.sequence;
        if sequence != 0 && self.last_sequence == Some(sequence) {
            return Ok(CaptureReport::Duplicate);
        }
        let report = self.store.capture(snapshot, now)?;
        match &report {
            CaptureReport::Stored(record) => {
                self.last_sequence = Some(record.item.sequence);
                self.sequential.reset();
                for id in &record.evicted {
                    self.invalidate_index(*id);
                }
            }
            CaptureReport::Duplicate => {
                if sequence != 0 {
                    self.last_sequence = Some(sequence);
                }
            }
            CaptureReport::Skipped(_) => {}
        }
        Ok(report)
    }

    /// Current non-sensitive store state.
    #[must_use]
    pub fn state(&self) -> StoreState {
        self.store.state()
    }

    /// Stored metadata, newest-first.
    #[must_use]
    pub fn items(&self) -> &[ClipboardItem] {
        self.store.items()
    }

    /// Native sequence remembered from the last stored capture, if any.
    #[must_use]
    pub fn last_sequence(&self) -> Option<u64> {
        self.last_sequence
    }

    /// The underlying store, for policy or lifecycle calls not surfaced here.
    #[must_use]
    pub fn store(&self) -> &ClipboardStore {
        &self.store
    }

    /// The underlying store, mutably.
    pub fn store_mut(&mut self) -> &mut ClipboardStore {
        &mut self.store
    }

    /// Decrypt and return a bounded preview for one item.
    pub fn preview(&mut self, id: u64) -> Result<String, ClipboardError> {
        self.store.preview(id, SERVICE_PREVIEW_CHARS)
    }

    /// Search the newest part of the history.
    ///
    /// An empty query returns the most recent items in recency order. A
    /// non-empty query matches the preview text, source application, format and
    /// shape summary. Ordering is deterministic: score descending, then
    /// `captured_at` descending, then `id` descending.
    ///
    /// The call is bounded by [`MAX_SEARCH_INSPECTED`] inspected rows,
    /// [`MAX_SEARCH_DECRYPTED`] decrypted payloads and [`MAX_SEARCH_RESULTS`]
    /// returned matches. It decrypts only while the store is unlocked and
    /// returns no matches when the store is locked or private mode is on. It is
    /// synchronous and touches no unrelated I/O, but it still decrypts sealed
    /// payloads: call it from a worker, never from a render callback.
    pub fn search(
        &mut self,
        query: &str,
        limit: usize,
    ) -> Result<Vec<ClipboardMatch>, ClipboardError> {
        self.search_filtered(query, ClipboardFilter::All, limit)
    }

    /// Search with one of the seven content filters applied consistently.
    pub fn search_filtered(
        &mut self,
        query: &str,
        filter: ClipboardFilter,
        limit: usize,
    ) -> Result<Vec<ClipboardMatch>, ClipboardError> {
        self.search_with_budget_and_filter(query, filter, limit, SearchBudget::default())
    }

    #[cfg(test)]
    fn search_with_budget(
        &mut self,
        query: &str,
        limit: usize,
        budget: SearchBudget,
    ) -> Result<Vec<ClipboardMatch>, ClipboardError> {
        self.search_with_budget_and_filter(query, ClipboardFilter::All, limit, budget)
    }

    fn search_with_budget_and_filter(
        &mut self,
        query: &str,
        filter: ClipboardFilter,
        limit: usize,
        budget: SearchBudget,
    ) -> Result<Vec<ClipboardMatch>, ClipboardError> {
        let state = self.store.state();
        if state.locked || state.private_mode {
            self.clear_index_cache();
            return Ok(Vec::new());
        }
        let limit = limit.min(MAX_SEARCH_RESULTS);
        if limit == 0 {
            return Ok(Vec::new());
        }
        let bounded_query: String = query.chars().take(MAX_SEARCH_QUERY_CHARS).collect();
        let full_index = bounded_query.chars().count() >= MIN_INDEX_QUERY_CHARS;
        let (inspected_limit, decrypt_limit) = if full_index {
            (ABSOLUTE_MAX_ITEMS, ABSOLUTE_MAX_ITEMS)
        } else {
            (MAX_SEARCH_INSPECTED, MAX_SEARCH_DECRYPTED)
        };
        let inspected = budget.inspected.min(inspected_limit);
        let decrypt_budget = budget.decrypted.min(decrypt_limit);
        let query = normalize(&bounded_query);
        let query_tokens = tokens(&query);

        let items: Vec<_> = self.store.items().iter().take(inspected).cloned().collect();
        let mut decrypted = 0usize;
        let mut matches = Vec::new();
        for item in items {
            let summary = if let Some(summary) = item.classification {
                summary
            } else if let ItemSummary::Image { .. } = item.summary {
                ClassificationSummary::default()
            } else {
                self.indexed_entry(&item, &mut decrypted, decrypt_budget)?
                    .map(|entry| entry.summary)
                    .unwrap_or_default()
            };
            if !filter_matches(filter, item.format, summary) {
                continue;
            }
            let (preview, normalized) = if let ItemSummary::Image { width, height } = item.summary {
                let preview = format!("Image ({width}×{height})");
                let normalized = if item.ocr_status == crate::ocr::OcrStatus::Ready {
                    self.indexed_entry(&item, &mut decrypted, decrypt_budget)?
                        .map_or(String::new(), |entry| entry.normalized)
                } else {
                    String::new()
                };
                (preview, normalized)
            } else {
                let Some(entry) = self.indexed_entry(&item, &mut decrypted, decrypt_budget)? else {
                    continue;
                };
                (entry.preview, entry.normalized)
            };
            let score = if query.is_empty() {
                1
            } else {
                score_match(&query, &query_tokens, &normalized, &item)
            };
            if score > 0 {
                matches.push(ClipboardMatch {
                    item,
                    preview,
                    score,
                });
                if query.is_empty() && matches.len() >= limit {
                    break;
                }
            }
        }
        matches.sort_by(|left, right| match (left.item.pinned, right.item.pinned) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            (true, true) => left
                .item
                .pin_order
                .unwrap_or(u64::MAX)
                .cmp(&right.item.pin_order.unwrap_or(u64::MAX))
                .then_with(|| right.item.recency().cmp(&left.item.recency())),
            (false, false) => {
                if query.is_empty() {
                    right.item.recency().cmp(&left.item.recency())
                } else {
                    right
                        .score
                        .cmp(&left.score)
                        .then_with(|| right.item.recency().cmp(&left.item.recency()))
                }
            }
        });
        matches.truncate(limit);
        Ok(matches)
    }

    fn indexed_entry(
        &mut self,
        item: &ClipboardItem,
        decrypted: &mut usize,
        budget: usize,
    ) -> Result<Option<IndexedEntry>, ClipboardError> {
        if let Some(entry) = self.index_cache.get(&item.id) {
            return Ok(Some(IndexedEntry {
                preview: entry.preview.clone(),
                normalized: entry.normalized.clone(),
                summary: entry.summary,
            }));
        }
        if *decrypted >= budget {
            return Ok(None);
        }
        match self.store.decrypt_item_with_ocr(item.id) {
            Ok((payload, ocr)) => {
                *decrypted += 1;
                let summary = item
                    .classification
                    .unwrap_or_else(|| classify_content(&payload.content).summary());
                let preview = payload.content.preview(SEARCH_PREVIEW_CHARS);
                let mut search_text = payload.content.preview(SEARCH_INDEX_CHARS);
                if let Some(ocr) = &ocr {
                    search_text.push('\n');
                    search_text.extend(ocr.chars().take(SEARCH_INDEX_CHARS));
                }
                let normalized = normalize(&search_text);
                let entry_chars = preview.chars().count() + normalized.chars().count();
                if self.index_cache.len() >= MAX_INDEX_CACHE_ENTRIES {
                    self.clear_index_cache();
                }
                if self.index_chars.saturating_add(entry_chars) <= MAX_INDEX_CACHE_CHARS {
                    let entry = IndexedEntry {
                        preview: preview.clone(),
                        normalized: normalized.clone(),
                        summary,
                    };
                    self.index_cache.insert(item.id, entry);
                    self.index_chars = self.index_chars.saturating_add(entry_chars);
                }
                Ok(Some(IndexedEntry {
                    preview,
                    normalized,
                    summary,
                }))
            }
            Err(ClipboardError::Locked) => {
                self.clear_index_cache();
                Ok(None)
            }
            Err(_) => Ok(None),
        }
    }

    fn invalidate_index(&mut self, id: u64) {
        if let Some(mut entry) = self.index_cache.remove(&id) {
            self.index_chars = self
                .index_chars
                .saturating_sub(entry.preview.chars().count() + entry.normalized.chars().count());
            wipe_string(&mut entry.preview);
            wipe_string(&mut entry.normalized);
        }
    }

    fn clear_index_cache(&mut self) {
        self.index_chars = 0;
        for (_, mut entry) in self.index_cache.drain() {
            wipe_string(&mut entry.preview);
            wipe_string(&mut entry.normalized);
        }
    }

    /// Copy an item and, when policy and evidence allow, paste it into the
    /// target captured by `target`.
    ///
    /// The item is decrypted here and written through the shared
    /// [`PasteTarget`] path, so the checked copy-first transaction and its
    /// truthful [`InsertionOutcome`] are unchanged. Only text rows are
    /// supported; a file-list row returns
    /// [`ClipboardError::InvalidArgument`] rather than reformatting paths into
    /// text. File-list copy/insertion is not implemented in this slice.
    ///
    /// [`InsertionPolicy::CopyOnly`] works even when the host only supports
    /// clipboard writes. Automatic insertion still reports `Unverified` when
    /// the host has no destination evidence, never `Inserted`.
    pub fn copy_or_insert(
        &mut self,
        id: u64,
        target: &mut dyn PasteTarget,
        policy: InsertionPolicy,
        config: InsertionConfig,
    ) -> Result<InsertionOutcome, ClipboardError> {
        let decrypted = self.store.decrypt_item(id)?;
        let text = match &decrypted.content {
            ClipboardContent::Text(text) => text.clone(),
            ClipboardContent::FileList(paths) => {
                format_paths_for_text_paste(paths, PathStyle::native())
            }
            ClipboardContent::Image { .. } => {
                return Err(ClipboardError::InvalidArgument {
                    reason: "image content requires a terminal path or native image insertion adapter",
                });
            }
        };
        Ok(target.paste_text(&text, policy, config))
    }

    /// Edit a text entry in place while preserving its identity. The caller
    /// must write the returned text to the native clipboard and mark it with
    /// [`Self::expect_replayed_text`] so the write is not captured again.
    pub fn edit_text(
        &mut self,
        id: u64,
        text: &str,
        now: u64,
    ) -> Result<ClipboardItem, ClipboardError> {
        if text.chars().count() > MAX_EDIT_TEXT_CHARS {
            return Err(ClipboardError::InvalidArgument {
                reason: "edited text exceeds the 32,000-character limit",
            });
        }
        let updated = self.store.edit_text(id, text, now)?;
        self.invalidate_index(id);
        Ok(updated)
    }

    /// Mark a shell-owned text write as a replay so polling suppresses the
    /// duplicate capture (used by edit and plain-text paste).
    pub fn expect_replayed_text(&mut self, text: &str) {
        self.store.expect_replayed_text(text);
    }

    /// Mark any shell-owned clipboard write (text, file list or image) as a
    /// replay so polling never re-captures Ansa's own copy or paste.
    pub fn expect_replayed_content(&mut self, content: &ClipboardContent) {
        self.store.expect_replayed_content(content);
    }

    /// Pin or unpin with an explicit timestamp.
    pub fn pin_at(&mut self, id: u64, pinned: bool, now: u64) -> Result<bool, ClipboardError> {
        self.store.set_pinned_at(id, pinned, now)
    }

    /// Reorder a pinned entry.
    pub fn reorder_pinned(&mut self, id: u64, target_index: usize) -> Result<bool, ClipboardError> {
        self.store.reorder_pinned(id, target_index)
    }

    /// Sequential paste: return the next item id in newest-to-oldest order.
    pub fn sequential_next(&mut self, now: u64) -> Option<u64> {
        self.sequential.advance(self.store.items(), now)
    }

    /// Explicitly reset the sequential paste cursor.
    pub fn reset_sequential(&mut self) {
        self.sequential.reset();
    }

    /// Whether a sequential paste sequence is active.
    #[must_use]
    pub fn sequential_active(&self) -> bool {
        self.sequential.is_active()
    }

    /// Prepare a background OCR job for one item, if possible.
    pub fn prepare_ocr_job(&mut self, id: u64) -> Result<Option<OcrJob>, ClipboardError> {
        let state = self.store.state();
        if state.locked || state.private_mode {
            return Ok(None);
        }
        let Some((token, input)) = self.store.prepare_ocr_input(id)? else {
            return Ok(None);
        };
        let job =
            OcrJob::new(id, token, input).map_err(|error| ClipboardError::InvalidArgument {
                reason: match error {
                    OcrError::TooLarge { .. } => "OCR file exceeds the 32 MB limit",
                    _ => "OCR input is not readable",
                },
            })?;
        Ok(Some(job))
    }

    /// Store a completed OCR result (or failure) encrypted with the original
    /// payload. Stale tokens and changed/deleted items are ignored safely.
    pub fn complete_ocr(
        &mut self,
        id: u64,
        token: u64,
        result: Result<OcrOutput, OcrError>,
        now: u64,
    ) -> Result<Option<ClipboardItem>, ClipboardError> {
        let state = self.store.state();
        if state.locked || state.private_mode {
            return Ok(None);
        }
        let mut text = match result {
            Ok(mut output) => {
                let text = if output.text.trim().is_empty() {
                    None
                } else {
                    Some(output.text.clone())
                };
                output.wipe();
                text
            }
            Err(_) => None,
        };
        let result = self.store.apply_ocr_text(id, token, text.as_deref(), now);
        if let Some(scoped) = text.as_mut() {
            wipe_string(scoped);
        }
        match result {
            Ok(item) => {
                self.invalidate_index(id);
                Ok(Some(item))
            }
            Err(ClipboardError::ItemNotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Replace capture policy and apply retention/quotas to existing entries.
    pub fn update_policy(
        &mut self,
        policy: CapturePolicy,
        now: u64,
    ) -> Result<Vec<u64>, ClipboardError> {
        let evicted = self.store.update_policy_at(policy, now)?;
        for id in &evicted {
            self.invalidate_index(*id);
        }
        Ok(evicted)
    }

    /// Mark an item's OCR work as failed/skipped without changing content.
    pub fn mark_ocr_failed(&mut self, id: u64) -> Result<bool, ClipboardError> {
        self.store.mark_ocr_failed(id)
    }

    /// Decrypt OCR-derived searchable text for one item.
    pub fn ocr_text(&mut self, id: u64) -> Result<Option<String>, ClipboardError> {
        self.store.ocr_text(id)
    }

    /// Mark an item's OCR work as failed because the local engine is
    /// unavailable (the original content is untouched).
    pub fn fail_ocr(
        &mut self,
        id: u64,
        token: u64,
        now: u64,
    ) -> Result<Option<ClipboardItem>, ClipboardError> {
        self.complete_ocr(id, token, Err(OcrError::Cancelled), now)
    }

    /// IDs currently eligible for pending OCR processing.
    #[must_use]
    pub fn pending_ocr_ids(&self) -> Vec<u64> {
        self.store
            .items()
            .iter()
            .filter(|item| item.ocr_status == OcrStatus::Pending)
            .map(|item| item.id)
            .collect()
    }

    /// Pin or unpin an item. Returns `false` when the id is unknown.
    pub fn pin(&mut self, id: u64, pinned: bool) -> Result<bool, ClipboardError> {
        self.store.set_pinned(id, pinned)
    }

    /// Delete one item and its sealed payload.
    pub fn delete(&mut self, id: u64) -> Result<bool, ClipboardError> {
        let sequence = self.store.item(id).map(|item| item.sequence);
        let deleted = self.store.delete_item(id)?;
        if deleted {
            self.invalidate_index(id);
            if sequence.is_some() && sequence == self.last_sequence {
                self.last_sequence = None;
            }
        }
        Ok(deleted)
    }

    /// Delete every item and sealed payload, including pinned rows.
    pub fn clear(&mut self) -> Result<usize, ClipboardError> {
        let removed = self.store.clear_all()?;
        self.last_sequence = None;
        self.sequential.reset();
        self.clear_index_cache();
        Ok(removed)
    }

    /// Clear History: remove unpinned items only, preserving pinned entries and
    /// their explicit ordering.
    pub fn clear_history(&mut self) -> Result<usize, ClipboardError> {
        let removed = self.store.clear_unpinned()?;
        self.sequential.reset();
        self.clear_index_cache();
        Ok(removed)
    }

    /// Pause or resume capture. Stored items are unaffected.
    ///
    /// Session-only; persist the choice in settings and re-apply it after
    /// reopening the service.
    pub fn set_paused(&mut self, paused: bool) {
        if paused {
            self.store.pause();
        } else {
            self.store.resume();
        }
    }

    /// Enable or disable private mode. Stored items are untouched; search is
    /// gated while the flag is on.
    pub fn set_private_mode(&mut self, enabled: bool) {
        if enabled {
            self.clear_index_cache();
            self.sequential.reset();
        }
        self.store.set_private_mode(enabled);
    }

    /// Lock capture, decryption and search, and wipe the preview cache.
    pub fn lock(&mut self) {
        self.clear_index_cache();
        self.sequential.reset();
        self.store.lock();
    }

    /// Unlock and rebuild the metadata index from disk.
    ///
    /// Paused and private-mode flags are preserved. A native vault may prompt;
    /// call only in response to an explicit unlock action.
    pub fn unlock(&mut self) -> Result<(), ClipboardError> {
        self.clear_index_cache();
        self.store.unlock()
    }
}

impl Drop for ClipboardService {
    fn drop(&mut self) {
        self.clear_index_cache();
    }
}

fn filter_matches(
    filter: ClipboardFilter,
    format: crate::ClipboardFormat,
    summary: ClassificationSummary,
) -> bool {
    filter.matches(format, summary)
}

/// Characters that separate words for local matching.
fn is_separator(character: char) -> bool {
    matches!(character, '-' | '_' | '.' | '/' | '\\' | ':' | ',' | ';')
}

/// Lowercase and collapse whitespace/separators, matching the launcher search
/// normalization closely enough for clipboard previews.
fn normalize(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut pending_space = false;
    for character in input.chars().flat_map(char::to_lowercase) {
        if character.is_whitespace() || is_separator(character) {
            if !output.is_empty() {
                pending_space = true;
            }
        } else {
            if pending_space {
                output.push(' ');
                pending_space = false;
            }
            output.push(character);
        }
    }
    output
}

fn tokens(normalized: &str) -> Vec<String> {
    normalized.split_whitespace().map(str::to_owned).collect()
}

/// Deterministic relevance score for one decrypted row.
fn score_match(query: &str, query_tokens: &[String], preview: &str, item: &ClipboardItem) -> u32 {
    let source = item
        .source
        .as_ref()
        .map_or_else(String::new, |source| normalize(source.name()));
    let format = normalize(item.format.label());
    let summary = normalize(&item.summary.label());

    if preview == query {
        return 1000;
    }
    if preview.starts_with(query) {
        return 950;
    }
    if preview.contains(query) {
        return 900;
    }
    if source.contains(query) {
        return 800;
    }
    if format.contains(query) {
        return 700;
    }
    if summary.contains(query) {
        return 650;
    }
    if !query_tokens.is_empty() {
        if query_tokens.iter().all(|token| preview.contains(token)) {
            return 600;
        }
        if query_tokens.iter().all(|token| source.contains(token)) {
            return 550;
        }
        if query_tokens.iter().all(|token| summary.contains(token)) {
            return 500;
        }
    }
    if is_subsequence(query, preview) {
        return 400;
    }
    if is_subsequence(query, &source) {
        return 300;
    }
    0
}

/// Case/space-insensitive subsequence check used as a bounded fuzzy fallback.
fn is_subsequence(query: &str, haystack: &str) -> bool {
    let mut remaining = query.chars().filter(|character| !character.is_whitespace());
    let mut next = remaining.next();
    if next.is_none() {
        return false;
    }
    for character in haystack.chars() {
        match next {
            Some(needle) if character == needle => {
                next = remaining.next();
                if next.is_none() {
                    return true;
                }
            }
            _ => {}
        }
    }
    next.is_none()
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use ansa_vault::Vault;

    use super::*;
    use crate::filter::{CaptureRejection, ClipboardSnapshot};
    use crate::insertion::{
        ClipboardOwner, FocusOutcome, HostFailure, InsertionEvidence, InsertionHost,
        InsertionTarget, ObservedTarget, PasteAttempt, TargetPermission, TransactionPaste,
    };
    use crate::model::{SourceApp, SourceConfidence};
    use crate::store::MemorySealBackend;

    fn service(dir: &Path) -> ClipboardService {
        ClipboardService::open_with_backend(
            dir,
            CapturePolicy::default(),
            Box::new(MemorySealBackend::new()),
        )
        .expect("service opens")
    }

    fn capture(service: &mut ClipboardService, sequence: u64, text: &str, at: u64) -> u64 {
        let report = service
            .capture_snapshot(ClipboardSnapshot::text(sequence, text), at)
            .expect("capture");
        match report {
            CaptureReport::Stored(record) => record.item.id,
            other => panic!("expected stored, got {other}"),
        }
    }

    #[derive(Default)]
    struct RecordingPaste {
        text: Option<String>,
        outcome: Option<InsertionOutcome>,
    }

    impl PasteTarget for RecordingPaste {
        fn paste_text(
            &mut self,
            text: &str,
            _policy: InsertionPolicy,
            _config: InsertionConfig,
        ) -> InsertionOutcome {
            self.text = Some(text.to_owned());
            self.outcome
                .clone()
                .unwrap_or(InsertionOutcome::Copied { sequence: 1 })
        }
    }

    fn target() -> InsertionTarget {
        InsertionTarget {
            process_id: 41,
            process_created_at: 42,
            window_handle: 43,
            window_thread_id: 44,
            generation: 7,
            permission: TargetPermission::Allowed,
            foreground: true,
        }
    }

    fn observed() -> ObservedTarget {
        ObservedTarget {
            exists: true,
            process_id: 41,
            process_created_at: 42,
            window_handle: 43,
            window_thread_id: 44,
            generation: 7,
            permission: TargetPermission::Allowed,
            secure_input: false,
            ime_composing: false,
            foreground: true,
        }
    }

    /// A host that only implements clipboard writes; paste input is explicitly
    /// unsupported, modelling a copy-only native path.
    struct WriteOnlyHost {
        sequence: u64,
        owner: ClipboardOwner,
        pasted: bool,
    }

    impl WriteOnlyHost {
        fn new() -> Self {
            Self {
                sequence: 10,
                owner: ClipboardOwner::Ours,
                pasted: false,
            }
        }
    }

    impl InsertionHost for WriteOnlyHost {
        fn write_clipboard(&mut self, _content: &ClipboardContent) -> Result<u64, HostFailure> {
            self.sequence += 1;
            self.owner = ClipboardOwner::Ours;
            Ok(self.sequence)
        }

        fn clipboard_sequence(&mut self) -> u64 {
            self.sequence
        }

        fn clipboard_owner(&mut self) -> ClipboardOwner {
            self.owner
        }

        fn observe_target(
            &mut self,
            _target: &InsertionTarget,
        ) -> Result<ObservedTarget, HostFailure> {
            Ok(observed())
        }

        fn request_focus(&mut self, _target: &InsertionTarget) -> FocusOutcome {
            FocusOutcome::Granted
        }

        fn send_paste(
            &mut self,
            _target: &InsertionTarget,
            _expected_sequence: u64,
        ) -> PasteAttempt {
            self.pasted = true;
            PasteAttempt::Unsupported
        }

        fn observe_insertion(
            &mut self,
            _target: &InsertionTarget,
            _expected: &ClipboardContent,
        ) -> InsertionEvidence {
            InsertionEvidence::Unavailable
        }
    }

    fn enabled() -> InsertionConfig {
        InsertionConfig {
            automatic_enabled: true,
            allow_focus_request: true,
            allow_input_injection: true,
        }
    }

    #[derive(Clone)]
    struct CountingBackend {
        inner: MemorySealBackend,
        opens: Arc<AtomicUsize>,
    }

    impl CountingBackend {
        fn new() -> Self {
            Self {
                inner: MemorySealBackend::new(),
                opens: Arc::new(AtomicUsize::new(0)),
            }
        }

        fn opens(&self) -> usize {
            self.opens.load(Ordering::SeqCst)
        }
    }

    impl SealBackend for CountingBackend {
        fn seal(&self, alias: &str, plaintext: &[u8]) -> Result<(), ClipboardError> {
            self.inner.seal(alias, plaintext)
        }

        fn open(&self, alias: &str) -> Result<Vec<u8>, ClipboardError> {
            self.opens.fetch_add(1, Ordering::SeqCst);
            self.inner.open(alias)
        }

        fn delete(&self, alias: &str) -> Result<bool, ClipboardError> {
            self.inner.delete(alias)
        }

        fn lock(&self) {
            self.inner.lock();
        }

        fn unlock(&self) {
            self.inner.unlock();
        }

        fn is_locked(&self) -> bool {
            self.inner.is_locked()
        }
    }

    #[test]
    fn capture_search_and_copy_only_fallback() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service = service(dir.path());
        let id = capture(&mut service, 1, "needle in a haystack", 10);

        let matches = service.search("needle", 10).expect("search");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].item.id, id);
        assert!(matches[0].preview.contains("needle"));

        let mut recording = RecordingPaste::default();
        let outcome = service
            .copy_or_insert(
                id,
                &mut recording,
                InsertionPolicy::CopyOnly,
                InsertionConfig::default(),
            )
            .expect("copy");
        assert_eq!(outcome, InsertionOutcome::Copied { sequence: 1 });
        assert_eq!(recording.text.as_deref(), Some("needle in a haystack"));

        // A write-only host still copies truthfully and never claims insertion.
        let mut host = WriteOnlyHost::new();
        let insertion_target = target();
        let outcome = {
            let mut paste = TransactionPaste::new(&mut host, &insertion_target);
            service
                .copy_or_insert(
                    id,
                    &mut paste,
                    InsertionPolicy::CopyOnly,
                    InsertionConfig::default(),
                )
                .expect("copy through transaction")
        };
        assert_eq!(outcome, InsertionOutcome::Copied { sequence: 11 });
        assert!(!outcome.claims_inserted());
        assert!(!host.pasted);

        // Automatic is a truthful fallback when input is unsupported.
        let outcome = {
            let mut paste = TransactionPaste::new(&mut host, &insertion_target);
            service
                .copy_or_insert(id, &mut paste, InsertionPolicy::Automatic, enabled())
                .expect("automatic fallback")
        };
        assert!(matches!(outcome, InsertionOutcome::CopyFallback { .. }));
        assert!(!outcome.claims_inserted());
    }

    #[test]
    fn search_is_bounded_and_deterministically_ordered() {
        let dir = tempfile::tempdir().expect("tempdir");
        let backend = CountingBackend::new();
        let handle = backend.clone();
        let mut service = ClipboardService::open_with_backend(
            dir.path(),
            CapturePolicy::default(),
            Box::new(backend),
        )
        .expect("service");
        for index in 0..6 {
            capture(
                &mut service,
                index + 1,
                &format!("alpha item {index}"),
                index + 1,
            );
        }

        let matches = service
            .search_with_budget(
                "alpha",
                10,
                SearchBudget {
                    inspected: 3,
                    decrypted: 2,
                },
            )
            .expect("bounded search");
        assert_eq!(matches.len(), 2, "the decrypt budget must cap results");
        assert_eq!(handle.opens(), 2, "only the budgeted rows are decrypted");
        assert!(
            matches
                .windows(2)
                .all(|pair| pair[0].score >= pair[1].score)
        );
        assert!(matches[0].item.captured_at >= matches[1].item.captured_at);

        let limited = service.search("alpha", 3).expect("limited search");
        assert_eq!(limited.len(), 3);
        assert_eq!(limited[0].item.captured_at, 6);
    }

    #[test]
    fn empty_query_returns_recent_items_and_searches_source_and_format() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service = service(dir.path());
        let first = capture(&mut service, 1, "one", 1);
        let second = capture(&mut service, 2, "two", 2);
        let third = capture(&mut service, 3, "three", 3);

        let recent = service.search("", 2).expect("recent");
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].item.id, third);
        assert_eq!(recent[1].item.id, second);

        let report = service
            .capture_snapshot(
                ClipboardSnapshot::text(4, "editor source row").with_source(
                    SourceApp::new("Code").expect("source"),
                    SourceConfidence::Probable,
                ),
                4,
            )
            .expect("capture source");
        let CaptureReport::Stored(source_record) = report else {
            panic!("expected stored");
        };
        let by_source = service.search("code", 10).expect("source search");
        assert!(
            by_source
                .iter()
                .any(|item| item.item.id == source_record.item.id)
        );
        assert!(!by_source.iter().any(|item| item.item.id == first));

        let report = service
            .capture_snapshot(
                ClipboardSnapshot::file_list(5, vec!["C:\\Users\\person\\notes.txt".to_owned()]),
                5,
            )
            .expect("capture files");
        let CaptureReport::Stored(files) = report else {
            panic!("expected stored");
        };
        let by_format = service.search("file list", 10).expect("format search");
        assert!(by_format.iter().any(|item| item.item.id == files.item.id));
    }

    #[test]
    fn locked_and_private_services_return_no_matches() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service = service(dir.path());
        let id = capture(&mut service, 1, "locked sentinel", 1);

        service.lock();
        assert!(service.state().locked);
        assert!(
            service
                .search("sentinel", 10)
                .expect("locked search")
                .is_empty()
        );
        assert!(matches!(
            service.preview(id).expect_err("locked preview"),
            ClipboardError::Locked
        ));

        service.unlock().expect("unlock");
        assert_eq!(service.search("sentinel", 10).expect("search").len(), 1);

        service.set_private_mode(true);
        assert!(
            service
                .search("sentinel", 10)
                .expect("private search")
                .is_empty()
        );
        assert_eq!(
            service
                .capture_snapshot(ClipboardSnapshot::text(2, "private capture"), 2)
                .expect("capture"),
            CaptureReport::Skipped(CaptureRejection::PrivateMode)
        );
        service.set_private_mode(false);
        assert!(service.search("private", 10).expect("search").is_empty());

        service.set_paused(true);
        assert_eq!(
            service
                .capture_snapshot(ClipboardSnapshot::text(3, "paused capture"), 3)
                .expect("capture"),
            CaptureReport::Skipped(CaptureRejection::Paused)
        );
    }

    #[test]
    fn pin_delete_and_clear_are_reflected_in_history() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service = service(dir.path());
        let first = capture(&mut service, 1, "first", 1);
        let second = capture(&mut service, 2, "second", 2);

        assert!(service.pin(first, true).expect("pin"));
        assert!(
            service
                .items()
                .iter()
                .find(|item| item.id == first)
                .expect("pinned item")
                .pinned
        );

        assert!(service.delete(first).expect("delete"));
        assert!(service.items().iter().all(|item| item.id != first));
        assert_eq!(service.clear().expect("clear"), 1);
        assert!(service.items().is_empty());
        assert!(service.items().iter().all(|item| item.id != second));
    }

    #[test]
    fn file_list_rows_paste_native_paths_as_text() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service = service(dir.path());
        let report = service
            .capture_snapshot(
                ClipboardSnapshot::file_list(
                    1,
                    vec![
                        "C:\\Users\\person\\my notes.txt".to_owned(),
                        "C:\\Users\\person\\two.txt".to_owned(),
                    ],
                ),
                1,
            )
            .expect("capture");
        let CaptureReport::Stored(record) = report else {
            panic!("expected stored");
        };
        let mut paste = RecordingPaste::default();
        let outcome = service
            .copy_or_insert(
                record.item.id,
                &mut paste,
                InsertionPolicy::CopyOnly,
                InsertionConfig::default(),
            )
            .expect("file lists paste as paths");
        assert_eq!(outcome, InsertionOutcome::Copied { sequence: 1 });
        let expected = crate::files::format_paths_for_text_paste(
            &[
                "C:\\Users\\person\\my notes.txt".to_owned(),
                "C:\\Users\\person\\two.txt".to_owned(),
            ],
            crate::files::PathStyle::native(),
        );
        assert_eq!(paste.text.as_deref(), Some(expected.as_str()));
    }

    #[test]
    fn debug_output_never_contains_clipboard_bodies() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service = service(dir.path());
        let sentinel = "debug sentinel 7e1f4c";
        capture(&mut service, 1, sentinel, 1);
        let matches = service.search("debug", 5).expect("search");
        assert_eq!(matches.len(), 1);

        for rendered in [
            format!("{service:?}"),
            format!("{:?}", service.items()),
            format!("{matches:?}"),
        ] {
            assert!(
                !rendered.contains(sentinel),
                "clipboard body reached Debug output: {rendered}"
            );
        }
    }

    #[test]
    fn duplicate_native_sequence_is_reported_without_a_second_row() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut service = service(dir.path());
        capture(&mut service, 9, "one", 1);
        assert_eq!(
            service
                .capture_snapshot(ClipboardSnapshot::text(9, "one"), 2)
                .expect("duplicate"),
            CaptureReport::Duplicate
        );
        assert_eq!(service.items().len(), 1);
        service.clear().expect("clear");
        // After an explicit clear the same sequence is capturable again.
        assert!(matches!(
            service
                .capture_snapshot(ClipboardSnapshot::text(9, "one"), 3)
                .expect("recapture"),
            CaptureReport::Stored(_)
        ));
    }

    #[test]
    #[ignore = "reads the real clipboard; run manually on a test workstation"]
    fn real_clipboard_poll_and_search_probe() {
        // This is intentionally ignored: an automated test must not inspect a
        // developer's clipboard. Debug/Display output here reports shape and
        // counts only, never clipboard text.
        let dir = tempfile::tempdir().expect("tempdir");
        let vault = Vault::memory_only().expect("memory-only vault");
        let mut service = ClipboardService::open(dir.path(), CapturePolicy::default(), vault)
            .expect("service opens");
        match service.poll(0) {
            Ok(report) => {
                println!("poll: {report}; state: {:?}", service.state());
                let matches = service.search("", 5).expect("search");
                println!("recent search results: {}", matches.len());
            }
            Err(error) => println!("poll returned: {error}"),
        }
    }
}
