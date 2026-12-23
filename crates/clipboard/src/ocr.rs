//! Local OCR and PDF text extraction.
//!
//! OCR is optional and offline. On Windows 10/11 image OCR and scanned-PDF
//! raster OCR use the built-in `Windows.Media.Ocr` / `Windows.Data.Pdf` engines
//! when a language pack is installed. Elsewhere (and as a fallback) image OCR
//! uses the local `tesseract` executable. The built-in PDF text extractor
//! decodes uncompressed and Flate-compressed content streams; when local
//! Poppler tools are installed the backend can fall back to `pdftotext`, and
//! scanned pages can be rasterized with `pdftoppm` and passed to `tesseract`.
//! Missing tools are reported as explicitly unavailable, never as success.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// Maximum file/document size accepted for OCR processing (32 MiB).
pub const MAX_OCR_BYTES: usize = 32 * 1024 * 1024;
/// Maximum PDF pages processed.
pub const MAX_OCR_PAGES: usize = 64;
/// Maximum characters stored from one OCR result.
pub const MAX_OCR_TEXT_CHARS: usize = 256 * 1024;
/// Maximum queued OCR jobs.
pub const MAX_QUEUED_OCR_JOBS: usize = 16;

/// Processing state persisted as non-sensitive metadata.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OcrStatus {
    /// Entry is not an OCR-eligible image/PDF.
    #[default]
    NotApplicable,
    /// Entry is queued/waiting for local OCR.
    Pending,
    /// Searchable OCR text is stored encrypted alongside the original.
    Ready,
    /// OCR could not be completed (missing engine, corrupt file, etc).
    Failed,
}

/// Non-sensitive OCR failure reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OcrError {
    /// Local OCR tooling is not installed/usable.
    Unavailable(String),
    /// Input exceeds [`MAX_OCR_BYTES`].
    TooLarge { bytes: usize },
    /// Content is not supported for OCR.
    Unsupported,
    /// Corrupt or unreadable file.
    Corrupt(&'static str),
    /// The job was cancelled before completion.
    Cancelled,
    /// The local engine ran but failed.
    EngineFailed(String),
}

impl std::fmt::Display for OcrError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable(reason) => write!(formatter, "Local OCR is unavailable: {reason}"),
            Self::TooLarge { bytes } => write!(
                formatter,
                "File is {bytes} bytes; OCR supports up to {MAX_OCR_BYTES} bytes"
            ),
            Self::Unsupported => formatter.write_str("This content type does not support OCR"),
            Self::Corrupt(reason) => write!(formatter, "OCR input is not readable: {reason}"),
            Self::Cancelled => formatter.write_str("OCR was cancelled"),
            Self::EngineFailed(reason) => write!(formatter, "Local OCR failed: {reason}"),
        }
    }
}

impl std::error::Error for OcrError {}

/// OCR input prepared from decrypted clipboard content.
#[derive(Clone, PartialEq, Eq)]
pub enum OcrInput {
    /// Clipboard image bytes in a format accepted by the OCR backend.
    Image(Vec<u8>),
    /// A native clipboard image whose encoding is converted on the worker.
    ImageEncoded {
        /// Raw native image bytes.
        bytes: Vec<u8>,
        /// Native image encoding.
        encoding: crate::ImageEncoding,
    },
    /// PDF document bytes.
    Pdf(Vec<u8>),
    /// A local PDF file path read on the background worker.
    PdfPath(std::path::PathBuf),
}

impl std::fmt::Debug for OcrInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Image(bytes) => formatter
                .debug_struct("OcrInput::Image")
                .field("bytes", &bytes.len())
                .finish(),
            Self::ImageEncoded { bytes, encoding } => formatter
                .debug_struct("OcrInput::ImageEncoded")
                .field("bytes", &bytes.len())
                .field("encoding", encoding)
                .finish(),
            Self::Pdf(bytes) => formatter
                .debug_struct("OcrInput::Pdf")
                .field("bytes", &bytes.len())
                .finish(),
            Self::PdfPath(path) => formatter
                .debug_struct("OcrInput::PdfPath")
                .field("extension", &path.extension())
                .finish(),
        }
    }
}

impl OcrInput {
    /// Overwrite owned input buffers.
    pub fn wipe(&mut self) {
        match self {
            Self::Image(bytes) | Self::ImageEncoded { bytes, .. } | Self::Pdf(bytes) => {
                crate::content::wipe_bytes(bytes)
            }
            Self::PdfPath(_) => {}
        }
    }

    /// Input byte length.
    #[must_use]
    pub fn byte_len(&self) -> usize {
        match self {
            Self::Image(bytes) | Self::ImageEncoded { bytes, .. } | Self::Pdf(bytes) => bytes.len(),
            Self::PdfPath(path) => std::fs::metadata(path).map_or(0, |meta| meta.len() as usize),
        }
    }

    /// Enforce the 32 MiB processing limit before any decode.
    pub fn validate_size(&self) -> Result<(), OcrError> {
        if self.byte_len() > MAX_OCR_BYTES {
            Err(OcrError::TooLarge {
                bytes: self.byte_len(),
            })
        } else if self.byte_len() == 0 {
            Err(OcrError::Corrupt("empty input"))
        } else {
            Ok(())
        }
    }
}

/// One queued background OCR request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrJob {
    /// Clipboard item identifier.
    pub item_id: u64,
    /// Generation token used to discard stale completions.
    pub token: u64,
    /// Decrypted input bytes.
    pub input: OcrInput,
}

impl OcrJob {
    /// Construct and validate a job.
    pub fn new(item_id: u64, token: u64, input: OcrInput) -> Result<Self, OcrError> {
        input.validate_size()?;
        Ok(Self {
            item_id,
            token,
            input,
        })
    }
}

/// Extracted text result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrOutput {
    /// Extracted text (bounded).
    pub text: String,
    /// Number of pages/images processed.
    pub pages_processed: usize,
    /// Native document size when a PDF was processed.
    pub source_bytes: usize,
}

impl OcrOutput {
    /// Overwrite owned extracted text.
    pub fn wipe(&mut self) {
        crate::content::wipe_string(&mut self.text);
    }
}

/// PDF extraction detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PdfExtraction {
    /// Extracted text (bounded).
    pub text: String,
    /// Pages processed (at most [`MAX_OCR_PAGES`]).
    pub pages_processed: usize,
    /// Total page objects observed, if known.
    pub pages_total: usize,
}

/// Local OCR backend. Production uses [`LocalOcrBackend`]; tests may inject a
/// deterministic double without touching the filesystem or external tools.
pub trait OcrBackend: Send + Sync {
    /// Run OCR on image bytes.
    fn recognize_image(&self, image: &[u8]) -> Result<OcrOutput, OcrError>;
    /// Extract text from a PDF, with OCR fallback where available.
    fn extract_pdf(&self, pdf: &[u8]) -> Result<OcrOutput, OcrError>;
}

/// Local offline OCR backend using `tesseract` and optional Poppler utilities.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalOcrBackend;

impl LocalOcrBackend {
    /// Create the local backend.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl OcrBackend for LocalOcrBackend {
    fn recognize_image(&self, image: &[u8]) -> Result<OcrOutput, OcrError> {
        if image.is_empty() {
            return Err(OcrError::Corrupt("empty image"));
        }
        if image.len() > MAX_OCR_BYTES {
            return Err(OcrError::TooLarge { bytes: image.len() });
        }
        #[cfg(windows)]
        {
            match windows_ocr::recognize_png(image) {
                Ok(text) => {
                    return Ok(OcrOutput {
                        text: bound_text(text),
                        pages_processed: 1,
                        source_bytes: image.len(),
                    });
                }
                Err(OcrError::Unavailable(_)) => {
                    // Fall back to tesseract when the OS OCR language pack is
                    // missing, but not when the local tesseract is also absent.
                }
                Err(error) => {
                    if resolve_tool("tesseract").is_none() {
                        return Err(error);
                    }
                }
            }
        }
        let temp = TempDir::new()?;
        let image_path = temp.path().join("input.png");
        write_private(&image_path, image)?;
        let text = run_tesseract(&image_path)?;
        Ok(OcrOutput {
            text: bound_text(text),
            pages_processed: 1,
            source_bytes: image.len(),
        })
    }

    fn extract_pdf(&self, pdf: &[u8]) -> Result<OcrOutput, OcrError> {
        if pdf.is_empty() {
            return Err(OcrError::Corrupt("empty PDF"));
        }
        if pdf.len() > MAX_OCR_BYTES {
            return Err(OcrError::TooLarge { bytes: pdf.len() });
        }
        let builtin = extract_pdf_text(pdf)?;
        if !builtin.text.trim().is_empty() {
            return Ok(OcrOutput {
                text: bound_text(builtin.text),
                pages_processed: builtin.pages_processed,
                source_bytes: pdf.len(),
            });
        }
        // Windows OS OCR can rasterize PDF pages without Poppler or Tesseract.
        #[cfg(windows)]
        {
            match windows_ocr::recognize_pdf(pdf) {
                Ok((text, pages)) => {
                    return Ok(OcrOutput {
                        text: bound_text(text),
                        pages_processed: pages.max(builtin.pages_processed.max(1)),
                        source_bytes: pdf.len(),
                    });
                }
                Err(OcrError::Unavailable(_)) => {}
                Err(error) => {
                    if resolve_tool("pdftotext").is_none() && resolve_tool("tesseract").is_none() {
                        return Err(error);
                    }
                }
            }
        }
        // Fallback 1: local pdftotext (handles compressed/xref streams).
        if let Some(text) = try_pdftotext(pdf)?
            && !text.trim().is_empty()
        {
            return Ok(OcrOutput {
                text: bound_text(text),
                pages_processed: builtin.pages_processed.max(1),
                source_bytes: pdf.len(),
            });
        }
        // Fallback 2: rasterize with pdftoppm and OCR pages with tesseract.
        let text = try_pdf_ocr(pdf)?;
        Ok(OcrOutput {
            text: bound_text(text),
            pages_processed: builtin.pages_processed.max(1),
            source_bytes: pdf.len(),
        })
    }
}

fn bound_text(mut text: String) -> String {
    if text.chars().count() > MAX_OCR_TEXT_CHARS {
        text = text.chars().take(MAX_OCR_TEXT_CHARS).collect();
    }
    text
}

/// Extract text from a PDF without external tools.
///
/// Handles classic `N G obj` objects, page `/Contents` references, FlateDecode
/// streams and literal/hex text operands in `Tj`, `TJ`, `'` and `"` operators.
/// At most [`MAX_OCR_PAGES`] pages are inspected. PDFs using object streams
/// for their page tree should be handled by the optional `pdftotext` fallback.
pub fn extract_pdf_text(bytes: &[u8]) -> Result<PdfExtraction, OcrError> {
    if bytes.is_empty() {
        return Err(OcrError::Corrupt("empty PDF"));
    }
    if bytes.len() > MAX_OCR_BYTES {
        return Err(OcrError::TooLarge { bytes: bytes.len() });
    }
    let header_ok = bytes
        .get(..1024.min(bytes.len()))
        .unwrap_or(bytes)
        .windows(5)
        .any(|window| window == b"%PDF-");
    if !header_ok {
        return Err(OcrError::Corrupt("missing %PDF header"));
    }
    let objects = parse_objects(bytes);
    let mut page_content_refs: Vec<u32> = Vec::new();
    let mut page_objects: Vec<(u32, &[u8])> = objects
        .iter()
        .filter(|(_, body)| is_page_object(body))
        .map(|(id, body)| (*id, *body))
        .collect();
    page_objects.sort_by_key(|(id, _)| *id);
    let page_count = page_objects.len();
    for (_, body) in page_objects.iter().take(MAX_OCR_PAGES) {
        collect_contents_refs(body, &mut page_content_refs);
    }
    // Some minimal PDFs inline content streams without a page /Contents ref.
    if page_content_refs.is_empty() {
        for (id, body) in objects.iter().take(MAX_OCR_PAGES * 4) {
            if body.windows(6).any(|w| w == b"stream") && !is_page_object(body) {
                page_content_refs.push(*id);
                if page_content_refs.len() >= MAX_OCR_PAGES {
                    break;
                }
            }
        }
    }
    let mut text = String::new();
    let mut processed = 0usize;
    let mut seen = std::collections::BTreeSet::new();
    for id in page_content_refs {
        if processed >= MAX_OCR_PAGES || !seen.insert(id) {
            continue;
        }
        let Some((_, body)) = objects.iter().find(|(candidate, _)| *candidate == id) else {
            continue;
        };
        let Some(stream) = stream_data(body) else {
            continue;
        };
        let mut decoded = if body_contains(body, b"/FlateDecode") {
            inflate(stream).unwrap_or_default()
        } else {
            stream.to_vec()
        };
        extract_content_stream_text(&decoded, &mut text);
        crate::content::wipe_bytes(&mut decoded);
        processed += 1;
        if text.chars().count() >= MAX_OCR_TEXT_CHARS {
            break;
        }
    }
    Ok(PdfExtraction {
        text: bound_text(text),
        pages_processed: processed.max(if page_count > 0 { 1 } else { 0 }),
        pages_total: page_count,
    })
}

impl PartialEq for LocalOcrBackend {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}
impl Eq for LocalOcrBackend {}

/// Ordered bounded OCR queue enforcing one active job at a time.
#[derive(Debug, Default)]
pub struct OcrQueue {
    active: Option<OcrJob>,
    queued: std::collections::VecDeque<OcrJob>,
}

impl OcrQueue {
    /// Create an empty queue.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Submit a job. Duplicate item ids replace queued entries; when the queue
    /// is full the oldest queued job is dropped (its item returns to pending
    /// when retried) rather than growing without bound.
    pub fn submit(&mut self, job: OcrJob) {
        if let Some(active) = &self.active
            && active.item_id == job.item_id
        {
            return;
        }
        self.queued.retain(|queued| queued.item_id != job.item_id);
        if self.queued.len() >= MAX_QUEUED_OCR_JOBS {
            self.queued.pop_front();
        }
        self.queued.push_back(job);
    }

    /// Take the next job when no job is active.
    pub fn next_job(&mut self) -> Option<OcrJob> {
        if self.active.is_some() {
            return None;
        }
        self.active = self.queued.pop_front();
        self.active.clone()
    }

    /// Mark the active job finished.
    pub fn finish(&mut self) {
        self.active = None;
    }

    /// Cancel the active job and all queued jobs.
    pub fn cancel_all(&mut self) {
        self.active = None;
        self.queued.clear();
    }

    /// Cancel one item's job (active or queued).
    pub fn cancel(&mut self, item_id: u64) {
        if self
            .active
            .as_ref()
            .is_some_and(|job| job.item_id == item_id)
        {
            self.active = None;
        }
        self.queued.retain(|job| job.item_id != item_id);
    }

    /// Number of queued jobs (excluding the active one).
    #[must_use]
    pub fn queued_len(&self) -> usize {
        self.queued.len()
    }

    /// Whether a job is active.
    #[must_use]
    pub fn has_active(&self) -> bool {
        self.active.is_some()
    }
}

/// Process one OCR job with a backend, respecting size limits.
pub fn process_ocr_job(job: &OcrJob, backend: &dyn OcrBackend) -> Result<OcrOutput, OcrError> {
    job.input.validate_size()?;
    match &job.input {
        OcrInput::Image(bytes) => backend.recognize_image(bytes),
        OcrInput::ImageEncoded { bytes, encoding } => {
            let mut png = encode_native_image(bytes, *encoding)?;
            let result = backend.recognize_image(&png);
            crate::content::wipe_bytes(&mut png);
            result
        }
        OcrInput::Pdf(bytes) => backend.extract_pdf(bytes),
        OcrInput::PdfPath(path) => {
            let metadata = std::fs::metadata(path)
                .map_err(|_| OcrError::Corrupt("PDF file is no longer readable"))?;
            if metadata.len() > MAX_OCR_BYTES as u64 {
                return Err(OcrError::TooLarge {
                    bytes: metadata.len() as usize,
                });
            }
            let mut bytes =
                std::fs::read(path).map_err(|_| OcrError::Corrupt("PDF file could not be read"))?;
            let result = backend.extract_pdf(&bytes);
            crate::content::wipe_bytes(&mut bytes);
            result
        }
    }
}

/// Resolved local OCR/PDF tool availability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrAvailability {
    /// Resolved local `tesseract` executable, when installed.
    pub tesseract: Option<std::path::PathBuf>,
    /// Resolved local `pdftotext` executable, when installed.
    pub pdftotext: Option<std::path::PathBuf>,
    /// Resolved local `pdftoppm` executable, when installed.
    pub pdftoppm: Option<std::path::PathBuf>,
    /// Built-in PDF text extraction is always compiled in.
    pub builtin_pdf_text: bool,
    /// Built-in OS OCR engine is available (Windows 10/11 `Windows.Media.Ocr`).
    pub system_ocr: bool,
}

impl OcrAvailability {
    /// Image OCR can run locally.
    #[must_use]
    pub fn image_ocr_available(&self) -> bool {
        self.system_ocr || self.tesseract.is_some()
    }

    /// Scanned-PDF raster OCR can run locally.
    #[must_use]
    pub fn pdf_raster_ocr_available(&self) -> bool {
        self.system_ocr || (self.tesseract.is_some() && self.pdftoppm.is_some())
    }

    /// Concise Settings status line.
    #[must_use]
    pub fn summary(&self) -> String {
        let engine = if self.system_ocr {
            "Windows OCR: available".to_owned()
        } else if self.tesseract.is_some() {
            "Tesseract: available".to_owned()
        } else {
            "Tesseract: not found (install locally or add it to PATH)".to_owned()
        };
        let pdf_text = if self.pdftotext.is_some() {
            "PDF text: built-in + pdftotext"
        } else {
            "PDF text: built-in"
        };
        let pdf_ocr = if self.pdf_raster_ocr_available() {
            "PDF OCR: available"
        } else {
            "PDF OCR: unavailable (needs pdftoppm + Tesseract)"
        };
        format!("{engine} · {pdf_text} · {pdf_ocr}")
    }
}

/// Discover local OCR and PDF tools from environment overrides, PATH and
/// well-known installation directories. Nothing is downloaded or bundled.
#[must_use]
pub fn ocr_availability() -> OcrAvailability {
    OcrAvailability {
        tesseract: resolve_tool("tesseract"),
        pdftotext: resolve_tool("pdftotext"),
        pdftoppm: resolve_tool("pdftoppm"),
        builtin_pdf_text: true,
        system_ocr: system_ocr_available(),
    }
}

/// Whether a local OCR engine is available.
#[must_use]
pub fn local_ocr_available() -> bool {
    system_ocr_available() || resolve_tool("tesseract").is_some()
}

fn system_ocr_available() -> bool {
    #[cfg(windows)]
    {
        static AVAILABLE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *AVAILABLE.get_or_init(windows_ocr::available)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn resolve_tool(name: &str) -> Option<PathBuf> {
    // Explicit user override for unusual installations or test fixtures.
    let env_name = format!("ANSA_{}_PATH", name.to_ascii_uppercase());
    if let Some(value) = std::env::var_os(&env_name) {
        let path = PathBuf::from(value);
        if path.is_file() {
            return Some(path);
        }
    }
    let executable_names: Vec<String> = if cfg!(windows) {
        let extensions =
            std::env::var("PATHEXT").unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_owned());
        let mut names = vec![name.to_owned()];
        for extension in extensions.split(';').filter(|value| !value.is_empty()) {
            names.push(format!("{name}{}", extension.to_ascii_lowercase()));
        }
        names
    } else {
        vec![name.to_owned()]
    };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            for candidate_name in &executable_names {
                let candidate = dir.join(candidate_name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    for dir in well_known_tool_dirs(name) {
        for candidate_name in &executable_names {
            let candidate = dir.join(candidate_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn well_known_tool_dirs(name: &str) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for variable in [
            "ProgramFiles",
            "ProgramFiles(x86)",
            "LOCALAPPDATA",
            "ProgramData",
        ] {
            let Some(base) = std::env::var_os(variable).map(PathBuf::from) else {
                continue;
            };
            match name {
                "tesseract" => {
                    dirs.push(base.join("Tesseract-OCR"));
                    dirs.push(base.join("Programs").join("Tesseract-OCR"));
                }
                "pdftotext" | "pdftoppm" => {
                    dirs.push(base.join("poppler").join("Library").join("bin"));
                    dirs.push(base.join("poppler").join("bin"));
                }
                _ => {}
            }
        }
        if let Some(profile) = std::env::var_os("USERPROFILE").map(PathBuf::from)
            && name == "tesseract"
        {
            dirs.push(
                profile
                    .join("scoop")
                    .join("apps")
                    .join("tesseract")
                    .join("current"),
            );
        }
    } else {
        for dir in [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/opt/local/bin",
            "/usr/bin",
        ] {
            dirs.push(PathBuf::from(dir));
        }
        // Homebrew/Linux keg paths for Tesseract when not linked into PATH.
        if name == "tesseract" {
            dirs.push(PathBuf::from("/opt/homebrew/opt/tesseract/bin"));
            dirs.push(PathBuf::from("/usr/local/opt/tesseract/bin"));
        }
    }
    dirs
}

fn encode_native_image(bytes: &[u8], encoding: crate::ImageEncoding) -> Result<Vec<u8>, OcrError> {
    if encoding == crate::ImageEncoding::Png {
        return Ok(bytes.to_vec());
    }
    let image = encoding.decode(bytes).ok_or(OcrError::Corrupt(
        "clipboard image could not be decoded for OCR",
    ))?;
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|_| OcrError::Corrupt("clipboard image could not be encoded for OCR"))?;
    Ok(png)
}

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn path(&self) -> &Path {
        &self.path
    }

    fn new() -> Result<Self, OcrError> {
        let base = std::env::temp_dir();
        let unique = format!(
            "ansa-ocr-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        );
        let path = base.join(unique);
        std::fs::create_dir_all(&path)
            .map_err(|_| OcrError::Unavailable("temp directory".into()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700));
        }
        Ok(Self { path })
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), OcrError> {
    std::fs::write(path, bytes).map_err(|_| OcrError::Unavailable("temp file write".into()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn run_tesseract(image_path: &Path) -> Result<String, OcrError> {
    let executable = resolve_tool("tesseract").ok_or_else(|| {
        OcrError::Unavailable("the local tesseract executable is not installed".into())
    })?;
    run_tesseract_at(image_path, &executable)
}

fn run_tesseract_at(image_path: &Path, executable: &Path) -> Result<String, OcrError> {
    let output = Command::new(executable)
        .arg(image_path)
        .arg("stdout")
        .arg("--psm")
        .arg("6")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                OcrError::Unavailable("the local tesseract executable is not installed".into())
            } else {
                OcrError::EngineFailed("could not start local OCR engine".into())
            }
        })?;
    if !output.status.success() {
        return Err(OcrError::EngineFailed(
            "local OCR engine returned an error".into(),
        ));
    }
    if output.stdout.len() > MAX_OCR_BYTES {
        return Err(OcrError::TooLarge {
            bytes: output.stdout.len(),
        });
    }
    String::from_utf8(output.stdout).map_err(|_| OcrError::Corrupt("OCR output is not UTF-8"))
}

fn try_pdftotext(pdf: &[u8]) -> Result<Option<String>, OcrError> {
    let Some(executable) = resolve_tool("pdftotext") else {
        return Ok(None);
    };
    let temp = TempDir::new()?;
    let input = temp.path.join("input.pdf");
    write_private(&input, pdf)?;
    let output = Command::new(&executable)
        .arg("-f")
        .arg("1")
        .arg("-l")
        .arg(MAX_OCR_PAGES.to_string())
        .arg("-layout")
        .arg("-enc")
        .arg("UTF-8")
        .arg(&input)
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| OcrError::EngineFailed("could not start pdftotext".into()))?;
    if !output.status.success() {
        return Ok(None);
    }
    Ok(String::from_utf8(output.stdout).ok())
}

fn try_pdf_ocr(pdf: &[u8]) -> Result<String, OcrError> {
    let (Some(pdftoppm), Some(tesseract)) = (resolve_tool("pdftoppm"), resolve_tool("tesseract"))
    else {
        return Err(OcrError::Unavailable(
            "no extractable PDF text and local pdftoppm/tesseract raster OCR is not installed"
                .into(),
        ));
    };
    let temp = TempDir::new()?;
    let input = temp.path().join("input.pdf");
    write_private(&input, pdf)?;
    let output = Command::new(&pdftoppm)
        .arg("-f")
        .arg("1")
        .arg("-l")
        .arg(MAX_OCR_PAGES.to_string())
        .arg("-r")
        .arg("150")
        .arg("-png")
        .arg(&input)
        .arg(temp.path.join("page"))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| OcrError::EngineFailed("could not start pdftoppm".into()))?;
    if !output.status.success() {
        return Err(OcrError::Corrupt("PDF could not be rasterized for OCR"));
    }
    let mut pages: Vec<PathBuf> = std::fs::read_dir(temp.path())
        .map_err(|_| OcrError::EngineFailed("could not enumerate rasterized pages".into()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.extension()
                .and_then(|extension| extension.to_str())
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        })
        .collect();
    pages.sort();
    let mut text = String::new();
    for page in pages.into_iter().take(MAX_OCR_PAGES) {
        let page_text = run_tesseract_at(&page, &tesseract)?;
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&page_text);
        if text.chars().count() >= MAX_OCR_TEXT_CHARS {
            break;
        }
    }
    if text.trim().is_empty() {
        return Err(OcrError::EngineFailed(
            "no text was extracted from the PDF".into(),
        ));
    }
    Ok(text)
}

fn inflate(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = flate2::read::ZlibDecoder::new(bytes);
    let mut output = Vec::new();
    decoder
        .by_ref()
        .take((MAX_OCR_BYTES + 1) as u64)
        .read_to_end(&mut output)
        .ok()?;
    if output.len() > MAX_OCR_BYTES {
        return None;
    }
    Some(output)
}

fn parse_objects(bytes: &[u8]) -> Vec<(u32, &[u8])> {
    let mut objects = Vec::new();
    let mut index = 0usize;
    while index + 3 < bytes.len() {
        let Some(relative) = find_subslice(&bytes[index..], b" obj") else {
            break;
        };
        let obj_marker = index + relative;
        // Find the start of this line for "N G obj".
        let line_start = bytes[..obj_marker]
            .iter()
            .rposition(|byte| *byte == b'\n' || *byte == b'\r')
            .map_or(0, |position| position + 1);
        let header = String::from_utf8_lossy(&bytes[line_start..obj_marker]);
        let mut numbers = header.split_whitespace().rev();
        let generation = numbers.next().and_then(|value| value.parse::<u32>().ok());
        let id = numbers.next().and_then(|value| value.parse::<u32>().ok());
        let body_start = obj_marker + 4;
        let Some(end_rel) = find_subslice(&bytes[body_start..], b"endobj") else {
            break;
        };
        let body_end = body_start + end_rel;
        if let (Some(id), Some(_generation)) = (id, generation) {
            objects.push((id, &bytes[body_start..body_end]));
        }
        index = body_end + 6;
    }
    objects
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn trim_ascii_start(value: &[u8]) -> &[u8] {
    value
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .map_or(&[], |position| &value[position..])
}

fn is_page_object(body: &[u8]) -> bool {
    let compact: Vec<u8> = body
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    find_subslice(&compact, b"/Type/Page").is_some()
        && find_subslice(&compact, b"/Type/Pages").is_none()
}

fn body_contains(body: &[u8], needle: &[u8]) -> bool {
    find_subslice(body, needle).is_some()
}

fn collect_contents_refs(body: &[u8], output: &mut Vec<u32>) {
    let Some(position) = find_subslice(body, b"/Contents") else {
        return;
    };
    let rest = trim_ascii_start(&body[position + 9..]);
    if rest.first().is_some_and(|byte| *byte == b'[') {
        let Some(end) = rest.iter().position(|byte| *byte == b']') else {
            return;
        };
        collect_all_refs(&rest[1..end], output);
    } else if let Some(reference) = parse_ref(rest) {
        output.push(reference);
    }
}

fn collect_all_refs(slice: &[u8], output: &mut Vec<u32>) {
    let mut index = 0;
    while let Some(relative) = find_subslice(&slice[index..], b"R") {
        let at = index + relative;
        // Look back over the two preceding integers.
        let prefix = String::from_utf8_lossy(&slice[index..at]);
        let mut parts = prefix.split_whitespace().rev();
        if let Some(generation) = parts.next()
            && generation.parse::<u32>().is_ok()
            && let Some(id) = parts.next().and_then(|value| value.parse::<u32>().ok())
        {
            output.push(id);
        }
        index = at + 1;
    }
}

fn parse_ref(bytes: &[u8]) -> Option<u32> {
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(64)]).to_string();
    let mut parts = text.split_whitespace();
    let id = parts.next()?.parse::<u32>().ok()?;
    let generation = parts.next()?;
    generation.parse::<u32>().ok()?;
    if parts.next()? == "R" { Some(id) } else { None }
}

fn stream_data(body: &[u8]) -> Option<&[u8]> {
    let start_marker = find_subslice(body, b"stream")?;
    let mut start = start_marker + 6;
    if body.get(start..start + 2) == Some(b"\r\n") {
        start += 2;
    } else if body.get(start) == Some(&b'\n') || body.get(start) == Some(&b'\r') {
        start += 1;
    }
    let end_rel = find_subslice(&body[start..], b"endstream")?;
    Some(&body[start..start + end_rel])
}

fn extract_content_stream_text(stream: &[u8], output: &mut String) {
    let mut index = 0;
    let mut last_was_text = false;
    while index < stream.len() {
        let byte = stream[index];
        if byte == b'(' {
            let (text, next) = parse_pdf_string(stream, index + 1);
            index = next;
            append_text(output, &text, last_was_text);
            last_was_text = false;
            continue;
        }
        if byte == b'<'
            && stream.get(index + 1) != Some(&b'<')
            && let Some(end_rel) = find_subslice(&stream[index + 1..], b">")
        {
            let hex = &stream[index + 1..index + 1 + end_rel];
            if let Some(text) = decode_hex_pdf_string(hex) {
                append_text(output, &text, last_was_text);
            }
            index = index + end_rel + 2;
            last_was_text = false;
            continue;
        }
        if stream[index..].starts_with(b"Tj")
            || stream[index..].starts_with(b"TJ")
            || stream[index..].starts_with(b"'")
            || stream[index..].starts_with(b"\"")
        {
            if stream[index..].starts_with(b"'") {
                output.push('\n');
            }
            last_was_text = stream[index..].starts_with(b"TJ");
            index += if stream[index..].starts_with(b"TJ") || stream[index..].starts_with(b"Tj") {
                2
            } else {
                1
            };
            continue;
        }
        if stream[index..].starts_with(b"Td")
            || stream[index..].starts_with(b"TD")
            || stream[index..].starts_with(b"T*")
            || stream[index..].starts_with(b"ET")
        {
            if !output.ends_with('\n') {
                output.push('\n');
            }
            last_was_text = false;
            index += 2;
            continue;
        }
        index += 1;
    }
}

fn append_text(output: &mut String, text: &str, space_before: bool) {
    if space_before && !output.ends_with('\n') && !output.ends_with(' ') {
        output.push(' ');
    }
    output.push_str(text);
}

fn parse_pdf_string(bytes: &[u8], mut index: usize) -> (String, usize) {
    let mut depth = 1usize;
    let mut raw = Vec::new();
    while index < bytes.len() {
        let byte = bytes[index];
        index += 1;
        match byte {
            b'\\' => {
                if index >= bytes.len() {
                    break;
                }
                let escaped = bytes[index];
                index += 1;
                match escaped {
                    b'n' => raw.push(b'\n'),
                    b'r' => raw.push(b'\r'),
                    b't' => raw.push(b'\t'),
                    b'b' => raw.push(0x08),
                    b'f' => raw.push(0x0c),
                    b'(' | b')' | b'\\' => raw.push(escaped),
                    b'\n' | b'\r' => {}
                    b'0'..=b'7' => {
                        let mut value = u32::from(escaped - b'0');
                        for _ in 0..2 {
                            if let Some(next) = bytes.get(index)
                                && (b'0'..=b'7').contains(next)
                            {
                                value = value * 8 + u32::from(*next - b'0');
                                index += 1;
                            } else {
                                break;
                            }
                        }
                        raw.push((value & 0xff) as u8);
                    }
                    other => raw.push(other),
                }
            }
            b'(' => {
                depth += 1;
                raw.push(byte);
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
                raw.push(byte);
            }
            _ => raw.push(byte),
        }
    }
    (decode_pdf_text_bytes(&raw), index)
}

fn decode_hex_pdf_string(hex: &[u8]) -> Option<String> {
    let filtered: Vec<u8> = hex
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    let mut bytes = Vec::with_capacity(filtered.len() / 2);
    let mut index = 0;
    while index + 1 < filtered.len() {
        let high = (filtered[index] as char).to_digit(16)? as u8;
        let low = (filtered[index + 1] as char).to_digit(16)? as u8;
        bytes.push(high * 16 + low);
        index += 2;
    }
    Some(decode_pdf_text_bytes(&bytes))
}

fn decode_pdf_text_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xfe, 0xff]) && bytes.len().is_multiple_of(2) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(windows)]
mod windows_ocr {
    use super::{MAX_OCR_PAGES, MAX_OCR_TEXT_CHARS, OcrError, TempDir, write_private};
    use windows::Data::Pdf::PdfDocument;
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::StorageFile;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::core::HSTRING;

    pub(super) fn available() -> bool {
        create_engine().is_ok()
    }

    fn create_engine() -> Result<OcrEngine, OcrError> {
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| {
            OcrError::Unavailable(
                "the Windows OCR language pack is not installed; add the language in Windows Settings"
                    .into(),
            )
        })
    }

    fn win_error(context: &'static str) -> impl FnOnce(windows::core::Error) -> OcrError {
        move |error| OcrError::EngineFailed(format!("{context}: {}", error.message()))
    }

    fn write_stream(bytes: &[u8]) -> Result<InMemoryRandomAccessStream, OcrError> {
        let stream =
            InMemoryRandomAccessStream::new().map_err(win_error("create memory stream"))?;
        let writer =
            DataWriter::CreateDataWriter(&stream).map_err(win_error("create image data writer"))?;
        writer
            .WriteBytes(bytes)
            .map_err(win_error("stage image bytes"))?;
        writer
            .StoreAsync()
            .map_err(win_error("store image bytes"))?
            .get()
            .map_err(win_error("store image bytes"))?;
        writer
            .FlushAsync()
            .map_err(win_error("flush image bytes"))?
            .get()
            .map_err(win_error("flush image bytes"))?;
        writer
            .DetachStream()
            .map_err(win_error("detach image stream"))?;
        stream.Seek(0).map_err(win_error("rewind image stream"))?;
        Ok(stream)
    }

    fn recognize_stream(
        stream: &InMemoryRandomAccessStream,
        engine: &OcrEngine,
    ) -> Result<String, OcrError> {
        let decoder = BitmapDecoder::CreateAsync(stream)
            .map_err(win_error("decode OCR image"))?
            .get()
            .map_err(win_error("decode OCR image"))?;
        let bitmap = decoder
            .GetSoftwareBitmapConvertedAsync(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Premultiplied,
            )
            .map_err(win_error("convert OCR image"))?
            .get()
            .map_err(win_error("convert OCR image"))?;
        let result = engine
            .RecognizeAsync(&bitmap)
            .map_err(win_error("run Windows OCR"))?
            .get()
            .map_err(win_error("run Windows OCR"))?;
        let text = result
            .Text()
            .map_err(win_error("read OCR text"))?
            .to_string_lossy();
        Ok(text)
    }

    pub(super) fn recognize_png(image: &[u8]) -> Result<String, OcrError> {
        let engine = create_engine()?;
        let decoded = image::load_from_memory(image)
            .map_err(|_| OcrError::Corrupt("image could not be decoded for OCR"))?;
        let max_dimension = OcrEngine::MaxImageDimension().unwrap_or(4096).max(1);
        let (width, height) = (decoded.width(), decoded.height());
        let bytes;
        let slice: &[u8] = if width > max_dimension || height > max_dimension {
            let scale = f64::from(max_dimension) / f64::from(width.max(height));
            let target_w = (f64::from(width) * scale).round().max(1.0) as u32;
            let target_h = (f64::from(height) * scale).round().max(1.0) as u32;
            let resized =
                decoded.resize_exact(target_w, target_h, image::imageops::FilterType::Triangle);
            let mut encoded = Vec::new();
            resized
                .write_to(
                    &mut std::io::Cursor::new(&mut encoded),
                    image::ImageFormat::Png,
                )
                .map_err(|_| OcrError::Corrupt("image could not be prepared for OCR"))?;
            bytes = encoded;
            &bytes
        } else {
            image
        };
        let stream = write_stream(slice)?;
        recognize_stream(&stream, &engine)
    }

    pub(super) fn recognize_pdf(pdf: &[u8]) -> Result<(String, usize), OcrError> {
        let engine = create_engine()?;
        let temp = TempDir::new()?;
        let path = temp.path().join("input.pdf");
        write_private(&path, pdf)?;
        let path_wide = HSTRING::from(path.to_string_lossy().as_ref());
        let file = StorageFile::GetFileFromPathAsync(&path_wide)
            .map_err(win_error("open PDF file"))?
            .get()
            .map_err(win_error("open PDF file"))?;
        let document = PdfDocument::LoadFromFileAsync(&file)
            .map_err(win_error("load PDF document"))?
            .get()
            .map_err(win_error("load PDF document"))?;
        let page_count = document
            .PageCount()
            .map_err(win_error("count PDF pages"))?
            .min(MAX_OCR_PAGES as u32);
        let mut text = String::new();
        let mut processed = 0usize;
        for index in 0..page_count {
            let page = document
                .GetPage(index)
                .map_err(win_error("read PDF page"))?;
            let stream =
                InMemoryRandomAccessStream::new().map_err(win_error("create PDF page stream"))?;
            page.RenderToStreamAsync(&stream)
                .map_err(win_error("render PDF page"))?
                .get()
                .map_err(win_error("render PDF page"))?;
            stream.Seek(0).map_err(win_error("rewind PDF page"))?;
            let page_text = recognize_stream(&stream, &engine)?;
            let _ = page.Close();
            processed += 1;
            if !page_text.trim().is_empty() {
                if !text.is_empty() {
                    text.push('\n');
                }
                text.push_str(&page_text);
            }
            if text.chars().count() >= MAX_OCR_TEXT_CHARS {
                break;
            }
        }
        if text.trim().is_empty() {
            return Err(OcrError::EngineFailed(
                "no text was extracted from the PDF".into(),
            ));
        }
        Ok((text, processed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simple_pdf(text_stream: &[u8], flate: bool) -> Vec<u8> {
        let mut pdf = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n3 0 obj\n<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>\nendobj\n4 0 obj\n<< /Length 10".to_vec();
        if flate {
            pdf.extend_from_slice(b" /Filter /FlateDecode");
        }
        pdf.extend_from_slice(b" >>\nstream\n");
        if flate {
            use std::io::Write as _;
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            encoder.write_all(text_stream).unwrap();
            pdf.extend_from_slice(&encoder.finish().unwrap());
        } else {
            pdf.extend_from_slice(text_stream);
        }
        pdf.extend_from_slice(b"\nendstream\nendobj\n%%EOF\n");
        pdf
    }

    #[test]
    fn pdf_text_extraction_decodes_literal_and_flate_streams() {
        let raw = simple_pdf(b"BT (Hello PDF) Tj ET", false);
        let extracted = extract_pdf_text(&raw).expect("extract");
        assert!(extracted.text.contains("Hello PDF"));
        assert_eq!(extracted.pages_total, 1);

        let flated = simple_pdf(b"BT [(Flated) -20 (text)] TJ ET", true);
        let extracted = extract_pdf_text(&flated).expect("extract flate");
        assert!(extracted.text.contains("Flated"));
        assert!(extracted.text.contains("text"));
    }

    #[test]
    fn corrupt_and_oversized_inputs_are_rejected() {
        assert_eq!(
            extract_pdf_text(b"not a pdf"),
            Err(OcrError::Corrupt("missing %PDF header"))
        );
        let oversized = OcrInput::Image(vec![0; MAX_OCR_BYTES + 1]);
        assert!(matches!(
            oversized.validate_size(),
            Err(OcrError::TooLarge { .. })
        ));
        assert_eq!(
            OcrInput::Image(Vec::new()).validate_size(),
            Err(OcrError::Corrupt("empty input"))
        );
    }

    struct FakeBackend;
    impl OcrBackend for FakeBackend {
        fn recognize_image(&self, image: &[u8]) -> Result<OcrOutput, OcrError> {
            Ok(OcrOutput {
                text: format!("recognized-{}", image.len()),
                pages_processed: 1,
                source_bytes: image.len(),
            })
        }
        fn extract_pdf(&self, pdf: &[u8]) -> Result<OcrOutput, OcrError> {
            Ok(OcrOutput {
                text: format!("pdf-{}", pdf.len()),
                pages_processed: 1,
                source_bytes: pdf.len(),
            })
        }
    }

    #[test]
    fn availability_summary_is_explicit_about_missing_tools() {
        let missing = OcrAvailability {
            tesseract: None,
            pdftotext: None,
            pdftoppm: None,
            builtin_pdf_text: true,
            system_ocr: false,
        };
        assert!(!missing.image_ocr_available());
        assert!(!missing.pdf_raster_ocr_available());
        let summary = missing.summary();
        assert!(summary.contains("Tesseract: not found"));
        assert!(summary.contains("PDF text: built-in"));
        assert!(summary.contains("PDF OCR: unavailable"));
        let present = OcrAvailability {
            tesseract: Some(PathBuf::from("tesseract")),
            pdftotext: Some(PathBuf::from("pdftotext")),
            pdftoppm: Some(PathBuf::from("pdftoppm")),
            builtin_pdf_text: true,
            system_ocr: false,
        };
        assert!(present.image_ocr_available());
        assert!(present.pdf_raster_ocr_available());
        let summary = present.summary();
        assert!(summary.contains("Tesseract: available"));
        assert!(summary.contains("built-in + pdftotext"));
        assert!(summary.contains("PDF OCR: available"));
    }

    #[test]
    fn pdf_path_job_extracts_builtin_text_without_tesseract() {
        let temp = std::env::temp_dir().join(format!(
            "ansa-ocr-pdf-path-{}-{}.pdf",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        std::fs::write(&temp, simple_pdf(b"BT (Built in PDF text) Tj ET", false)).unwrap();
        let job = OcrJob::new(1, 1, OcrInput::PdfPath(temp.clone())).unwrap();
        let output = process_ocr_job(&job, &LocalOcrBackend::new()).expect("builtin pdf");
        assert!(output.text.contains("Built in PDF text"));
        let _ = std::fs::remove_file(temp);
    }

    #[test]
    fn missing_tesseract_is_reported_as_unavailable() {
        if local_ocr_available() {
            return;
        }
        let error = LocalOcrBackend::new()
            .recognize_image(&[1, 2, 3])
            .expect_err("missing tesseract must fail");
        assert!(matches!(error, OcrError::Unavailable(_)), "{error:?}");
    }

    #[test]
    fn temporary_ocr_directory_is_removed_on_drop() {
        let temp = TempDir::new().expect("tempdir");
        let path = temp.path().to_owned();
        let file = path.join("input.png");
        write_private(&file, &[1, 2, 3]).unwrap();
        assert!(file.exists());
        drop(temp);
        assert!(!path.exists());
    }

    #[test]
    fn encoded_png_input_uses_worker_path() {
        let job = OcrJob::new(
            1,
            1,
            OcrInput::ImageEncoded {
                bytes: vec![1, 2, 3],
                encoding: crate::ImageEncoding::Png,
            },
        )
        .unwrap();
        let output = process_ocr_job(&job, &FakeBackend).unwrap();
        assert_eq!(output.text, "recognized-3");
    }

    #[test]
    fn queue_runs_one_job_at_a_time_and_bounds_entries() {
        let mut queue = OcrQueue::new();
        for id in 1..=20 {
            queue.submit(OcrJob::new(id, id, OcrInput::Image(vec![1])).unwrap());
        }
        assert!(queue.queued_len() <= MAX_QUEUED_OCR_JOBS);
        let first = queue.next_job().expect("first job");
        assert!(queue.has_active());
        assert!(queue.next_job().is_none(), "only one active job");
        let output = process_ocr_job(&first, &FakeBackend).unwrap();
        assert_eq!(output.text, "recognized-1");
        queue.finish();
        assert!(queue.next_job().is_some());
        queue.cancel_all();
        assert!(!queue.has_active());
        assert_eq!(queue.queued_len(), 0);
    }
}
