//! Background clipboard OCR worker.
//!
//! Runs one OCR job at a time off the UI thread. The UI owns the
//! `ClipboardService` and calls `prepare_ocr_job` / `complete_ocr`; this worker
//! only receives the decrypted job, executes it with the local OS/bundled
//! backend and returns the result. Cancellation increments a generation and
//! sets an atomic flag so a result that finishes after OCR was disabled or the
//! item changed is dropped instead of being committed.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use ansa_clipboard::{LocalOcrBackend, OcrError, OcrJob, OcrOutput, process_ocr_job};

enum OcrCommand {
    Job(OcrJob),
    Cancel,
    Shutdown,
}

/// One finished OCR job ready to be committed on the UI thread.
pub(crate) struct OcrCompletion {
    pub(crate) generation: u64,
    pub(crate) item_id: u64,
    pub(crate) token: u64,
    pub(crate) result: Result<OcrOutput, OcrError>,
}

pub(crate) struct OcrWorker {
    commands: Sender<OcrCommand>,
    completions: Receiver<OcrCompletion>,
    cancel: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    handle: Option<JoinHandle<()>>,
    pub(crate) active: Option<(u64, u64)>,
}

impl std::fmt::Debug for OcrWorker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OcrWorker")
            .field("active", &self.active.is_some())
            .finish_non_exhaustive()
    }
}

impl OcrWorker {
    pub(crate) fn new() -> Option<Self> {
        let (commands, command_rx) = mpsc::channel::<OcrCommand>();
        let (completion_tx, completions) = mpsc::channel::<OcrCompletion>();
        let cancel = Arc::new(AtomicBool::new(false));
        let generation = Arc::new(AtomicU64::new(0));
        let worker_cancel = Arc::clone(&cancel);
        let worker_generation = Arc::clone(&generation);
        let handle = std::thread::Builder::new()
            .name("ansa-clipboard-ocr".to_owned())
            .spawn(move || {
                let backend = LocalOcrBackend::new();
                while let Ok(command) = command_rx.recv() {
                    match command {
                        OcrCommand::Shutdown => break,
                        OcrCommand::Cancel => {
                            worker_cancel.store(true, Ordering::SeqCst);
                        }
                        OcrCommand::Job(job) => {
                            worker_cancel.store(false, Ordering::SeqCst);
                            let generation = worker_generation.load(Ordering::SeqCst);
                            let result = process_ocr_job(&job, &backend);
                            if worker_cancel.load(Ordering::SeqCst)
                                || worker_generation.load(Ordering::SeqCst) != generation
                            {
                                continue;
                            }
                            let _ = completion_tx.send(OcrCompletion {
                                generation,
                                item_id: job.item_id,
                                token: job.token,
                                result,
                            });
                        }
                    }
                }
            })
            .ok()?;
        Some(Self {
            commands,
            completions,
            cancel,
            generation,
            handle: Some(handle),
            active: None,
        })
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub(crate) fn submit(&mut self, job: OcrJob) {
        self.active = Some((job.item_id, job.token));
        let _ = self.commands.send(OcrCommand::Job(job));
    }

    /// Cancel the active job and advance the generation so any late result is
    /// discarded. Pending items remain pending in the store and resume when
    /// OCR is enabled again.
    pub(crate) fn cancel(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.cancel.store(true, Ordering::SeqCst);
        let _ = self.commands.send(OcrCommand::Cancel);
        self.active = None;
    }

    pub(crate) fn take_completions(&self) -> Vec<OcrCompletion> {
        self.completions.try_iter().collect()
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.active.is_none()
    }
}

impl Drop for OcrWorker {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.cancel.store(true, Ordering::SeqCst);
        let _ = self.commands.send(OcrCommand::Shutdown);
        if let Some(handle) = self.handle.take() {
            let _ = handle;
        }
    }
}
