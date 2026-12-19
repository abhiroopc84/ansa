//! Clipboard search/storage benchmark across realistic history sizes.
//!
//! Run with:
//!   cargo run --release -p ansa-clipboard --example history_bench
//!
//! The backend is an in-memory counting wrapper so the example measures
//! service/search behavior without disk noise while still exercising sealing
//! calls and reporting decryption (backend open) frequency.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use ansa_clipboard::{
    ABSOLUTE_MAX_BYTES, CapturePolicy, CaptureReport, ClipboardFilter, ClipboardService,
    ClipboardSnapshot, MemorySealBackend, OcrInput, OcrOutput, SealBackend,
};

struct CountingBackend {
    inner: MemorySealBackend,
    opens: Arc<AtomicUsize>,
}

impl SealBackend for CountingBackend {
    fn seal(&self, alias: &str, plaintext: &[u8]) -> Result<(), ansa_clipboard::ClipboardError> {
        self.inner.seal(alias, plaintext)
    }
    fn seal_replacing(
        &self,
        alias: &str,
        plaintext: &[u8],
        remove_aliases: &[&str],
    ) -> Result<(), ansa_clipboard::ClipboardError> {
        self.inner.seal_replacing(alias, plaintext, remove_aliases)
    }
    fn open(&self, alias: &str) -> Result<Vec<u8>, ansa_clipboard::ClipboardError> {
        self.opens.fetch_add(1, Ordering::Relaxed);
        self.inner.open(alias)
    }
    fn delete(&self, alias: &str) -> Result<bool, ansa_clipboard::ClipboardError> {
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
    fn encoded_memory_limit(&self) -> Option<usize> {
        Some(usize::MAX)
    }
    fn encoded_memory_cost(&self, _alias: &str, plaintext_len: usize) -> Option<usize> {
        Some(plaintext_len.max(1))
    }
}

fn policy(entries: usize) -> CapturePolicy {
    CapturePolicy {
        max_items: entries.max(1),
        max_bytes: ABSOLUTE_MAX_BYTES,
        max_item_bytes: 900 * 1024,
        max_age_secs: 0,
        ..CapturePolicy::default()
    }
}

fn service(entries: usize) -> (ClipboardService, Arc<AtomicUsize>) {
    let opens = Arc::new(AtomicUsize::new(0));
    let backend = CountingBackend {
        inner: MemorySealBackend::new(),
        opens: Arc::clone(&opens),
    };
    let dir = std::env::temp_dir().join(format!(
        "ansa-clipboard-bench-{}-{}",
        std::process::id(),
        entries
    ));
    let service = ClipboardService::open_with_backend(&dir, policy(entries), Box::new(backend))
        .expect("benchmark service");
    (service, opens)
}

fn capture_text(service: &mut ClipboardService, seq: u64, text: &str) -> u64 {
    match service
        .capture_snapshot(ClipboardSnapshot::text(seq, text), seq)
        .expect("capture")
    {
        CaptureReport::Stored(record) => record.item.id,
        other => panic!("expected stored: {other:?}"),
    }
}

fn percentile(values: &mut [u128], percent: usize) -> u128 {
    values.sort_unstable();
    values[(values.len().saturating_sub(1) * percent) / 100]
}

fn resident_bytes() -> usize {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[repr(C)]
        struct ProcessMemoryCounters {
            cb: u32,
            page_fault_count: u32,
            peak_working_set_size: usize,
            working_set_size: usize,
            quota_peak_paged_pool_usage: usize,
            quota_paged_pool_usage: usize,
            quota_peak_non_paged_pool_usage: usize,
            quota_non_paged_pool_usage: usize,
            pagefile_usage: usize,
            peak_pagefile_usage: usize,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
        }
        #[link(name = "psapi")]
        unsafe extern "system" {
            fn GetProcessMemoryInfo(
                process: *mut c_void,
                counters: *mut ProcessMemoryCounters,
                size: u32,
            ) -> i32;
        }
        let mut counters = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        // SAFETY: both calls use valid pointers and a correctly sized struct.
        let ok = unsafe {
            GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut counters,
                std::mem::size_of::<ProcessMemoryCounters>() as u32,
            )
        };
        if ok != 0 {
            counters.working_set_size
        } else {
            0
        }
    }
    #[cfg(not(windows))]
    {
        0
    }
}

fn unique_png_marker(index: usize) -> Vec<u8> {
    let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bytes.extend_from_slice(&(index as u32).to_le_bytes());
    bytes
}

fn run_scenario(
    name: &str,
    entries: usize,
    populate: impl FnOnce(&mut ClipboardService),
    query: &str,
) {
    let mem_before = resident_bytes();
    let (mut service, opens) = service(entries);
    let start = Instant::now();
    populate(&mut service);
    let capture_time = start.elapsed();
    let mem_after_populate = resident_bytes();
    assert_eq!(
        service.items().len(),
        entries,
        "scenario must keep every entry: {name}"
    );

    // Cold search: first query populates the bounded decrypted index.
    opens.store(0, Ordering::Relaxed);
    let start = Instant::now();
    let cold_hits = service.search(query, 200).expect("cold search");
    let cold_time = start.elapsed();
    let cold_opens = opens.load(Ordering::Relaxed);
    assert!(
        !cold_hits.is_empty(),
        "cold query must return matches: {name}"
    );

    // Warm searches hit the in-memory index without additional decryptions.
    let mut warm = Vec::with_capacity(20);
    for _ in 0..20 {
        let start = Instant::now();
        let hits = service.search(query, 200).expect("warm search");
        warm.push(start.elapsed().as_micros());
        assert_eq!(hits.len(), cold_hits.len());
    }
    let warm_p95 = percentile(&mut warm, 95);
    let warm_p50 = percentile(&mut warm, 50);
    let warm_opens = opens.load(Ordering::Relaxed) - cold_opens;

    // Filtered search and pinned-first ordering remain stable at scale.
    let _ = service
        .search_filtered("", ClipboardFilter::All, 200)
        .expect("filtered search");
    if let Some(first) = service.items().first().map(|item| item.id) {
        let _ = service.pin_at(first, true, 10_000_000).expect("pin");
        let pinned = service.search("", 20).expect("pinned search");
        assert_eq!(pinned.first().map(|hit| hit.item.id), Some(first));
        assert!(pinned.first().is_some_and(|hit| hit.item.pinned));
    }

    // Retention cleanup timing (evicts all unpinned rows).
    let cleanup_policy = CapturePolicy {
        retention: Some(ansa_domain::RetentionPreset::OneDay),
        ..policy(entries)
    };
    let start = Instant::now();
    let evicted = service
        .update_policy(cleanup_policy, 20_000_000)
        .expect("retention cleanup");
    let cleanup_time = start.elapsed();

    let mem_after_search = resident_bytes();
    println!(
        "{name:<16} n={entries:<5} capture={:>8.1}ms cold={:>7.2}ms
  warm p50={:>6}us p95={:>6}us decrypts cold={cold_opens} warm={warm_opens}
  hits cold={} cleanup={:>6.1}ms evicted={} mem(capture)={:>6.1}MiB mem(search)={:>6.1}MiB",
        capture_time.as_secs_f64() * 1000.0,
        cold_time.as_secs_f64() * 1000.0,
        warm_p50,
        warm_p95,
        cold_hits.len(),
        cleanup_time.as_secs_f64() * 1000.0,
        evicted.len(),
        mem_after_populate.saturating_sub(mem_before) as f64 / (1024.0 * 1024.0),
        mem_after_search.saturating_sub(mem_before) as f64 / (1024.0 * 1024.0),
    );
}

fn main() {
    let quick = std::env::args().any(|arg| arg == "--quick");
    let sizes: &[usize] = if quick {
        &[1_000]
    } else {
        &[1_000, 5_000, 10_000]
    };
    for &entries in sizes {
        run_scenario(
            "text",
            entries,
            |service| {
                for index in 0..entries {
                    let text = format!(
                        "clipboard entry {index} unique-term-{index} {}",
                        if index % 11 == 0 {
                            "https://example.com/path"
                        } else {
                            "plain text"
                        }
                    );
                    capture_text(service, index as u64 + 1, &text);
                }
            },
            &format!("unique-term-{}", entries - 10),
        );
    }
    // Large text entries (~8 KiB each).
    run_scenario(
        "large-text",
        1_000,
        |service| {
            for index in 0..1_000 {
                let mut text = format!("large entry {index} unique-term-{index}\n");
                while text.len() < 8 * 1024 {
                    text.push_str("lorem ipsum dolor sit amet consectetur adipiscing elit\n");
                }
                capture_text(service, index as u64 + 1, &text);
            }
        },
        "unique-term-990",
    );
    // Image-heavy history.
    run_scenario(
        "image-heavy",
        1_000,
        |service| {
            for index in 0..1_000 {
                let bytes = unique_png_marker(index);
                let _ = service
                    .capture_snapshot(
                        ClipboardSnapshot::image_data(index as u64 + 1, bytes, 64, 64),
                        index as u64 + 1,
                    )
                    .expect("capture image");
            }
        },
        "",
    );
    // File-heavy history.
    run_scenario(
        "file-heavy",
        1_000,
        |service| {
            for index in 0..1_000 {
                let paths = vec![
                    format!("C:\\Docs\\folder-{index}\\report.txt"),
                    format!("C:\\Docs\\folder-{index}\\notes with spaces.md"),
                ];
                let _ = service
                    .capture_snapshot(
                        ClipboardSnapshot::file_list(index as u64 + 1, paths),
                        index as u64 + 1,
                    )
                    .expect("capture files");
            }
        },
        "report",
    );
    // OCR-enabled image history with sealed OCR text and searchable content.
    let open_policy = CapturePolicy {
        ocr_enabled: true,
        ..policy(1_000)
    };
    let opens = Arc::new(AtomicUsize::new(0));
    let backend = CountingBackend {
        inner: MemorySealBackend::new(),
        opens: Arc::clone(&opens),
    };
    let dir = std::env::temp_dir().join(format!("ansa-clipboard-bench-ocr-{}", std::process::id()));
    let mut service = ClipboardService::open_with_backend(&dir, open_policy, Box::new(backend))
        .expect("ocr service");
    let start = Instant::now();
    for index in 0..1_000u64 {
        let report = service
            .capture_snapshot(
                ClipboardSnapshot::image_data(index + 1, unique_png_marker(index as usize), 64, 64),
                index + 1,
            )
            .expect("capture ocr image");
        let id = match report {
            CaptureReport::Stored(record) => record.item.id,
            other => panic!("expected stored: {other:?}"),
        };
        let job = service
            .prepare_ocr_job(id)
            .expect("job")
            .expect("ocr input");
        assert!(matches!(job.input, OcrInput::Image(_)));
        service
            .complete_ocr(
                id,
                job.token,
                Ok(OcrOutput {
                    text: format!("invoice number {index} searchable-ocr-{index}"),
                    pages_processed: 1,
                    source_bytes: 4,
                }),
                index + 1,
            )
            .expect("complete ocr");
    }
    let capture_time = start.elapsed();
    let mem = resident_bytes();
    opens.store(0, Ordering::Relaxed);
    let start = Instant::now();
    let cold = service.search("searchable-ocr-990", 200).expect("ocr cold");
    let cold_time = start.elapsed();
    let cold_opens = opens.load(Ordering::Relaxed);
    assert!(!cold.is_empty());
    let mut warm = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        let _ = service.search("searchable-ocr-990", 200).expect("ocr warm");
        warm.push(start.elapsed().as_micros());
    }
    let warm_opens = opens.load(Ordering::Relaxed) - cold_opens;
    println!(
        "{:<16} n={:<5} capture+ocr={:>8.1}ms cold={:>7.2}ms
  warm p50={:>6}us p95={:>6}us decrypts cold={cold_opens} warm={warm_opens}
  hits cold={} mem={:>6.1}MiB",
        "ocr-images",
        1_000,
        capture_time.as_secs_f64() * 1000.0,
        cold_time.as_secs_f64() * 1000.0,
        percentile(&mut warm, 50),
        percentile(&mut warm, 95),
        cold.len(),
        mem as f64 / (1024.0 * 1024.0),
    );
}
