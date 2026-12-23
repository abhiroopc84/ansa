//! Feature-level integration tests for clipboard parity behavior.

use std::path::Path;

use ansa_clipboard::{
    CapturePolicy, ClipboardContent, ClipboardFilter, ClipboardService, ClipboardSnapshot,
    MemorySealBackend, OcrOutput, OcrStatus,
};
use ansa_domain::RetentionPreset;

fn service(dir: &Path, policy: CapturePolicy) -> ClipboardService {
    ClipboardService::open_with_backend(dir, policy, Box::new(MemorySealBackend::new()))
        .expect("service opens")
}

fn capture_text(service: &mut ClipboardService, seq: u64, text: &str, now: u64) -> u64 {
    let report = service
        .capture_snapshot(ClipboardSnapshot::text(seq, text), now)
        .expect("capture");
    match report {
        ansa_clipboard::CaptureReport::Stored(record) => record.item.id,
        other => panic!("expected stored, got {other:?}"),
    }
}

#[test]
fn seven_filters_use_shared_classification() {
    let dir = tempfile::tempdir().unwrap();
    let mut service = service(dir.path(), CapturePolicy::default());
    let color = capture_text(&mut service, 1, "#ff0088", 1);
    let link = capture_text(&mut service, 2, "see https://example.com/docs now", 2);
    let email = capture_text(&mut service, 3, "reach me at person@example.com", 3);
    let plain = capture_text(&mut service, 4, "ordinary text", 4);

    let mut by = |filter| {
        service
            .search_filtered("", filter, 20)
            .unwrap()
            .into_iter()
            .map(|hit| hit.item.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(by(ClipboardFilter::Colors), vec![color]);
    assert_eq!(by(ClipboardFilter::Links), vec![link]);
    assert_eq!(by(ClipboardFilter::Emails), vec![email]);
    assert_eq!(by(ClipboardFilter::Text), vec![plain]);
    assert_eq!(by(ClipboardFilter::All).len(), 4);
    assert!(by(ClipboardFilter::Images).is_empty());
    assert!(by(ClipboardFilter::Files).is_empty());
}

#[test]
fn edit_preserves_identity_update_index_and_rejects_bad_input() {
    let dir = tempfile::tempdir().unwrap();
    let mut service = service(dir.path(), CapturePolicy::default());
    let id = capture_text(&mut service, 1, "original term", 10);
    let updated = service
        .edit_text(id, "edited line one\nline two", 25)
        .unwrap();
    assert_eq!(updated.id, id);
    assert_eq!(updated.modified_at, Some(25));
    assert_eq!(updated.summary.label(), "24 characters");
    assert_eq!(service.items()[0].id, id);
    assert!(
        service
            .search("edited", 10)
            .unwrap()
            .iter()
            .any(|hit| hit.item.id == id)
    );
    assert!(service.search("original", 10).unwrap().is_empty());
    let decrypted = service.store_mut().decrypt_item(id).unwrap();
    assert_eq!(
        decrypted.content,
        ClipboardContent::text("edited line one\nline two")
    );
    assert!(
        service
            .edit_text(id, "ghp_abcdefghijklmnopqrstuvwxyz", 26)
            .is_err()
    );
    let too_long = "a".repeat(ansa_clipboard::MAX_EDIT_TEXT_CHARS + 1);
    assert!(service.edit_text(id, &too_long, 27).is_err());
    assert!(matches!(
        service.edit_text(999, "missing", 28).unwrap_err(),
        ansa_clipboard::ClipboardError::ItemNotFound
    ));
}

#[test]
fn explicit_pin_ordering_unpin_and_clear_semantics_persist() {
    let dir = tempfile::tempdir().unwrap();
    let backend = MemorySealBackend::new();
    let mut service = ClipboardService::open_with_backend(
        dir.path(),
        CapturePolicy::default(),
        Box::new(backend.clone()),
    )
    .unwrap();
    let a = capture_text(&mut service, 1, "alpha", 1);
    let b = capture_text(&mut service, 2, "beta", 2);
    let c = capture_text(&mut service, 3, "gamma", 3);
    service.pin_at(a, true, 10).unwrap();
    service.pin_at(c, true, 11).unwrap();
    let order = |service: &mut ClipboardService| {
        service
            .search("", 20)
            .unwrap()
            .into_iter()
            .map(|hit| hit.item.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&mut service), vec![a, c, b]);
    service.reorder_pinned(c, 0).unwrap();
    assert_eq!(order(&mut service), vec![c, a, b]);
    // Unpinning returns the item as the newest unpinned entry.
    service.pin_at(a, false, 20).unwrap();
    assert_eq!(order(&mut service), vec![c, a, b]);
    // Persisted explicit order survives reopen.
    drop(service);
    let mut reopened = ClipboardService::open_with_backend(
        dir.path(),
        CapturePolicy::default(),
        Box::new(backend),
    )
    .unwrap();
    assert_eq!(order(&mut reopened), vec![c, a, b]);
    assert_eq!(reopened.items()[0].pin_order, Some(1));
    // Clear History removes unpinned rows and preserves the pinned one.
    assert_eq!(reopened.clear_history().unwrap(), 2);
    assert_eq!(order(&mut reopened), vec![c]);
    assert!(reopened.items()[0].pinned);
    // Delete All removes pinned rows too.
    assert_eq!(reopened.clear().unwrap(), 1);
    assert!(reopened.items().is_empty());
}

#[test]
fn retention_policy_prunes_existing_but_not_pinned() {
    let dir = tempfile::tempdir().unwrap();
    let mut service = service(dir.path(), CapturePolicy::default());
    let old = capture_text(&mut service, 1, "old", 10);
    service.pin_at(old, true, 10).unwrap();
    let old_unpinned = capture_text(&mut service, 2, "old unpinned", 900_000);
    let fresh = capture_text(&mut service, 3, "fresh", 1_000_000);
    let policy = CapturePolicy {
        retention: Some(RetentionPreset::OneDay),
        max_age_secs: RetentionPreset::OneDay.max_age_secs_at(1_000_000),
        ..CapturePolicy::default()
    };
    let evicted = service.update_policy(policy, 1_000_000).unwrap();
    assert_eq!(evicted, vec![old_unpinned]);
    let ids: Vec<u64> = service.items().iter().map(|item| item.id).collect();
    assert!(ids.contains(&old));
    assert!(ids.contains(&fresh));
}

#[test]
fn sequential_paste_stops_and_resets_on_capture_and_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let mut service = service(dir.path(), CapturePolicy::default());
    let _a = capture_text(&mut service, 1, "A", 100);
    let _b = capture_text(&mut service, 2, "B", 101);
    let c = capture_text(&mut service, 3, "C", 102);
    assert_eq!(service.sequential_next(110), Some(c));
    let b = service.items()[1].id;
    assert_eq!(service.sequential_next(111), Some(b));
    let a = service.items()[2].id;
    assert_eq!(service.sequential_next(112), Some(a));
    assert_eq!(service.sequential_next(113), None); // stop after oldest
    // New capture resets to newest.
    let d = capture_text(&mut service, 4, "D", 120);
    assert_eq!(service.sequential_next(121), Some(d));
    // One-minute idle timeout resets to newest.
    assert_eq!(service.sequential_next(181), Some(d));
    assert_eq!(service.sequential_next(182), Some(c));
    // Explicit reset.
    service.reset_sequential();
    assert_eq!(service.sequential_next(183), Some(d));
    // History order itself is unchanged by sequential activation.
    let ids: Vec<u64> = service.items().iter().map(|item| item.id).collect();
    assert_eq!(ids.len(), 4);
    assert!(ids.contains(&d));
    assert!(ids.contains(&a));
    assert!(ids.contains(&b));
}

#[test]
fn full_index_query_reaches_entries_beyond_the_recent_window() {
    let dir = tempfile::tempdir().unwrap();
    let policy = CapturePolicy {
        max_items: 1_100,
        max_bytes: ansa_clipboard::ABSOLUTE_MAX_BYTES,
        ..CapturePolicy::default()
    };
    let mut service = service(dir.path(), policy);
    let mut oldest = 0;
    for index in 1..=1_050u64 {
        let id = capture_text(
            &mut service,
            index,
            &format!("entry target-{index:04} body"),
            index,
        );
        if index == 1 {
            oldest = id;
        }
    }
    // A 3+ character query indexes the full history and finds the oldest row.
    let hits = service.search("target-0001", 20).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].item.id, oldest);
    // Pinned-first ordering remains stable under the full-index path.
    service.pin_at(oldest, true, 20_000).unwrap();
    let pinned = service.search("entry", 20).unwrap();
    assert_eq!(pinned[0].item.id, oldest);
    assert!(pinned[0].item.pinned);
}

#[test]
fn ocr_text_is_sealed_separate_and_searchable_without_replacing_original() {
    let dir = tempfile::tempdir().unwrap();
    let policy = CapturePolicy {
        ocr_enabled: true,
        ..CapturePolicy::default()
    };
    let mut service = service(dir.path(), policy);
    let original = vec![137, 80, 78, 71, 1, 2, 3, 4];
    let report = service
        .capture_snapshot(ClipboardSnapshot::image_data(1, original.clone(), 2, 2), 10)
        .unwrap();
    let id = match report {
        ansa_clipboard::CaptureReport::Stored(record) => record.item.id,
        other => panic!("expected stored, got {other:?}"),
    };
    assert_eq!(service.items()[0].ocr_status, OcrStatus::Pending);
    let job = service.prepare_ocr_job(id).unwrap().expect("ocr job");
    let updated = service
        .complete_ocr(
            id,
            job.token,
            Ok(OcrOutput {
                text: "invoice total 42".to_owned(),
                pages_processed: 1,
                source_bytes: 8,
            }),
            11,
        )
        .unwrap()
        .expect("updated item");
    assert_eq!(updated.ocr_status, OcrStatus::Ready);
    // OCR-derived text is searchable.
    let hits = service.search("invoice", 5).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].item.id, id);
    // Original image bytes are preserved.
    let decrypted = service.store_mut().decrypt_item(id).unwrap();
    match &decrypted.content {
        ClipboardContent::Image { bytes, .. } => assert_eq!(bytes, &original),
        _ => panic!("wrong content"),
    }
    // Stale token is rejected.
    assert!(
        service
            .complete_ocr(
                id,
                job.token,
                Ok(OcrOutput {
                    text: "stale".to_owned(),
                    pages_processed: 1,
                    source_bytes: 8,
                }),
                12
            )
            .is_err()
    );
    // Locked/private search stays gated.
    service.set_private_mode(true);
    assert!(service.search("invoice", 5).unwrap().is_empty());
    service.set_private_mode(false);
    assert_eq!(service.search("invoice", 5).unwrap().len(), 1);
}

#[test]
fn pdf_file_list_ocr_preserves_paths() {
    let dir = tempfile::tempdir().unwrap();
    let pdf_dir = tempfile::tempdir().unwrap();
    let pdf_path = pdf_dir.path().join("report.pdf");
    std::fs::write(&pdf_path, b"%PDF-1.4 test pdf bytes").unwrap();
    let path_string = pdf_path.to_string_lossy().into_owned();
    let policy = CapturePolicy {
        ocr_enabled: true,
        ..CapturePolicy::default()
    };
    let mut service = service(dir.path(), policy);
    let report = service
        .capture_snapshot(
            ClipboardSnapshot::file_list(1, vec![path_string.clone()]),
            10,
        )
        .unwrap();
    let id = match report {
        ansa_clipboard::CaptureReport::Stored(record) => record.item.id,
        other => panic!("expected stored, got {other:?}"),
    };
    let job = service.prepare_ocr_job(id).unwrap().expect("pdf ocr job");
    service
        .complete_ocr(
            id,
            job.token,
            Ok(OcrOutput {
                text: "quarterly report searchable".to_owned(),
                pages_processed: 1,
                source_bytes: 24,
            }),
            11,
        )
        .unwrap();
    assert_eq!(service.search("quarterly", 5).unwrap().len(), 1);
    let decrypted = service.store_mut().decrypt_item(id).unwrap();
    match &decrypted.content {
        ClipboardContent::FileList(paths) => assert_eq!(paths, &vec![path_string]),
        _ => panic!("wrong content"),
    }
}

#[test]
fn replay_suppression_covers_own_text_files_and_images() {
    let dir = tempfile::tempdir().unwrap();
    let mut service = service(dir.path(), CapturePolicy::default());
    let text = ClipboardContent::text("own copied text");
    service.expect_replayed_content(&text);
    let report = service
        .capture_snapshot(ClipboardSnapshot::text(10, "own copied text"), 1)
        .unwrap();
    assert!(matches!(report, ansa_clipboard::CaptureReport::Duplicate));

    let files = ClipboardContent::file_list(vec!["C:\\Temp\\a.txt".to_owned()]);
    service.expect_replayed_content(&files);
    let report = service
        .capture_snapshot(
            ClipboardSnapshot::file_list(11, vec!["C:\\Temp\\a.txt".to_owned()]),
            2,
        )
        .unwrap();
    assert!(matches!(report, ansa_clipboard::CaptureReport::Duplicate));

    let bytes = vec![137, 80, 78, 71];
    let image = ClipboardContent::image(bytes.clone(), 1, 1);
    service.expect_replayed_content(&image);
    let report = service
        .capture_snapshot(ClipboardSnapshot::image_data(12, bytes, 1, 1), 3)
        .unwrap();
    assert!(matches!(report, ansa_clipboard::CaptureReport::Duplicate));
}

#[test]
fn own_paste_replay_does_not_reset_the_sequential_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let mut service = service(dir.path(), CapturePolicy::default());
    let first = capture_text(&mut service, 1, "one", 1);
    let second = capture_text(&mut service, 2, "two", 2);
    let third = capture_text(&mut service, 3, "three", 3);
    assert_eq!(service.sequential_next(100), Some(third));
    service.expect_replayed_content(&ClipboardContent::text("three"));
    let report = service
        .capture_snapshot(ClipboardSnapshot::text(4, "three"), 101)
        .unwrap();
    assert!(matches!(report, ansa_clipboard::CaptureReport::Duplicate));
    assert_eq!(service.sequential_next(102), Some(second));
    assert_eq!(service.sequential_next(103), Some(first));
    assert_eq!(service.sequential_next(104), None);
}
