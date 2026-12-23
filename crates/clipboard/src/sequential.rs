//! Sequential paste cursor state, kept separate from history timestamps.

use crate::model::ClipboardItem;

/// Sequence expires when this many seconds have elapsed since the most recent
/// activation. Each activation refreshes the idle timer.
pub const SEQUENTIAL_TIMEOUT_SECS: u64 = 60;

/// Maximum number of ids remembered in one sequence.
pub const MAX_SEQUENCE_ITEMS: usize = 4096;

/// Newest-to-oldest id order used by sequential paste.
///
/// This deliberately ignores pin grouping so pinning an entry never changes
/// the paste sequence, and never mutates stored history order.
#[must_use]
pub fn history_order(items: &[ClipboardItem]) -> Vec<u64> {
    let mut ordered: Vec<&ClipboardItem> = items.iter().collect();
    ordered.sort_by(|left, right| {
        right
            .recency()
            .cmp(&left.recency())
            .then_with(|| right.id.cmp(&left.id))
    });
    ordered
        .into_iter()
        .take(MAX_SEQUENCE_ITEMS)
        .map(|item| item.id)
        .collect()
}

/// Cursor for sequential clipboard pasting.
#[derive(Debug, Default, Clone)]
pub struct SequentialPaste {
    /// Snapshot of ids in newest-to-oldest order.
    order: Vec<u64>,
    /// Next index to inspect in `order`.
    cursor: usize,
    /// When the current sequence began.
    started_at: Option<u64>,
    /// When the sequence was most recently advanced.
    last_activated_at: Option<u64>,
}

impl SequentialPaste {
    /// Create an inactive sequence.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Explicitly reset the sequence.
    pub fn reset(&mut self) {
        self.order.clear();
        self.cursor = 0;
        self.started_at = None;
        self.last_activated_at = None;
    }

    /// Whether a sequence is currently active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.started_at.is_some() && !self.order.is_empty()
    }

    /// Timestamp when the current sequence began, if active.
    #[must_use]
    pub fn started_at(&self) -> Option<u64> {
        self.started_at
    }

    /// Snapshot order of the current sequence (for diagnostics/tests).
    #[must_use]
    pub fn order(&self) -> &[u64] {
        &self.order
    }

    /// Advance and return the next live item id.
    ///
    /// - First activation starts a sequence at the newest entry.
    /// - A new clipboard id not present in the snapshot resets the sequence.
    /// - Elapsed time of at least [`SEQUENTIAL_TIMEOUT_SECS`] since the last
    ///   activation resets it.
    /// - Deleted ids are skipped; when no snapshotted id remains, the sequence
    ///   resets and returns `None`.
    /// - The cursor is non-wrapping: after the oldest entry the sequence stops
    ///   and returns `None` (the next activation starts a fresh sequence).
    pub fn advance(&mut self, items: &[ClipboardItem], now: u64) -> Option<u64> {
        let expired = self
            .last_activated_at
            .is_some_and(|last| now.saturating_sub(last) >= SEQUENTIAL_TIMEOUT_SECS);
        let live_ids: Vec<u64> = history_order(items);
        let new_item = live_ids.iter().any(|id| !self.order.contains(id));
        if self.started_at.is_none()
            || expired
            || new_item
            || self.order.is_empty()
            || !self.order.iter().any(|id| live_ids.contains(id))
        {
            self.order = live_ids;
            self.cursor = 0;
            self.started_at = (!self.order.is_empty()).then_some(now);
            self.last_activated_at = self.started_at;
        }
        if self.order.is_empty() {
            self.reset();
            return None;
        }
        while self.cursor < self.order.len() {
            let id = self.order[self.cursor];
            self.cursor += 1;
            if items.iter().any(|item| item.id == id) {
                self.last_activated_at = Some(now);
                return Some(id);
            }
        }
        self.reset();
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ClipboardFormat, ItemSummary, SourceConfidence};

    fn item(id: u64, at: u64) -> ClipboardItem {
        ClipboardItem {
            id,
            format: ClipboardFormat::Text,
            bytes: 4,
            captured_at: at,
            copy_count: 1,
            first_copied_at: Some(at),
            last_copied_at: Some(at),
            copy_order: 0,
            sequence: id,
            source: None,
            confidence: SourceConfidence::Unknown,
            pinned: false,
            pin_order: None,
            modified_at: None,
            classification: None,
            ocr_status: crate::ocr::OcrStatus::NotApplicable,
            summary: ItemSummary::Text { characters: 4 },
        }
    }

    fn history() -> Vec<ClipboardItem> {
        // Newest A (id 4), B (3), C (2), D (1).
        vec![item(4, 40), item(3, 30), item(2, 20), item(1, 10)]
    }

    #[test]
    fn pastes_newest_to_oldest_and_stops() {
        let items = history();
        let mut seq = SequentialPaste::new();
        assert_eq!(seq.advance(&items, 100), Some(4));
        assert_eq!(seq.advance(&items, 101), Some(3));
        assert_eq!(seq.advance(&items, 102), Some(2));
        assert_eq!(seq.advance(&items, 103), Some(1));
        assert_eq!(seq.advance(&items, 104), None);
        assert!(!seq.is_active());
        // A new activation after exhausting starts a fresh sequence.
        assert_eq!(seq.advance(&items, 105), Some(4));
        // History order is untouched.
        assert_eq!(
            items.iter().map(|i| i.id).collect::<Vec<_>>(),
            vec![4, 3, 2, 1]
        );
    }

    #[test]
    fn new_capture_resets_to_newest() {
        let items = history();
        let mut seq = SequentialPaste::new();
        assert_eq!(seq.advance(&items, 100), Some(4));
        assert_eq!(seq.advance(&items, 101), Some(3));
        let mut changed = items.clone();
        changed.insert(0, item(5, 200));
        assert_eq!(seq.advance(&changed, 102), Some(5));
        assert_eq!(seq.advance(&changed, 103), Some(4));
    }

    #[test]
    fn one_minute_idle_timeout_resets() {
        let items = history();
        let mut seq = SequentialPaste::new();
        assert_eq!(seq.advance(&items, 100), Some(4));
        assert_eq!(seq.advance(&items, 159), Some(3));
        // Still active: only 59 seconds have elapsed since the last activation.
        assert_eq!(seq.advance(&items, 218), Some(2));
        // 278 - 218 == 60 seconds idle -> reset to newest.
        assert_eq!(seq.advance(&items, 278), Some(4));
        assert_eq!(seq.advance(&items, 279), Some(3));
    }

    #[test]
    fn explicit_reset_starts_over() {
        let items = history();
        let mut seq = SequentialPaste::new();
        assert_eq!(seq.advance(&items, 100), Some(4));
        assert_eq!(seq.advance(&items, 101), Some(3));
        seq.reset();
        assert!(!seq.is_active());
        assert_eq!(seq.advance(&items, 102), Some(4));
    }

    #[test]
    fn deleted_entries_are_skipped_and_all_deleted_resets() {
        let items = history();
        let mut seq = SequentialPaste::new();
        assert_eq!(seq.advance(&items, 100), Some(4));
        let without_b: Vec<ClipboardItem> = items.iter().filter(|i| i.id != 3).cloned().collect();
        assert_eq!(seq.advance(&without_b, 101), Some(2));
        let mut single = SequentialPaste::new();
        let only_c: Vec<ClipboardItem> = items.iter().filter(|i| i.id == 2).cloned().collect();
        assert_eq!(single.advance(&only_c, 102), Some(2));
        assert_eq!(single.advance(&only_c, 103), None);
        let empty: Vec<ClipboardItem> = items.iter().filter(|i| i.id == 99).cloned().collect();
        assert_eq!(single.advance(&empty, 104), None);
        assert!(!single.is_active());
    }

    #[test]
    fn pinning_does_not_change_recency_sequence_order() {
        let mut items = history();
        items[3].pinned = true; // D pinned, still oldest in sequence.
        items[3].pin_order = Some(1);
        let mut seq = SequentialPaste::new();
        assert_eq!(seq.advance(&items, 100), Some(4));
        assert_eq!(seq.advance(&items, 101), Some(3));
        assert_eq!(seq.advance(&items, 102), Some(2));
        assert_eq!(seq.advance(&items, 103), Some(1));
    }
}
