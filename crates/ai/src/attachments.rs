//! Attachments: capability checks, up-front refusal, image downscaling and
//! text-file injection.

use base64::Engine;
use image::imageops::FilterType;

use crate::config::ModelCapabilities;
use crate::error::{AiError, AiResult};

/// Maximum edge (in pixels) an attached image is downscaled to.
pub const MAX_IMAGE_EDGE: u32 = 1568;
/// Maximum bytes accepted for one attached file.
pub const MAX_ATTACHMENT_BYTES: usize = 20 * 1024 * 1024;
/// Maximum characters injected from one text file.
pub const MAX_TEXT_CHARS: usize = 256 * 1024;
/// Maximum number of attachments per message.
pub const MAX_ATTACHMENTS: usize = 8;

/// Classification of one attachment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind {
    Image,
    Pdf,
    Text,
}

impl AttachmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Pdf => "pdf",
            Self::Text => "text",
        }
    }
}

/// Raw attachment supplied by the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentInput {
    pub name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// Prepared attachment ready for a provider request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedAttachment {
    pub id: String,
    pub name: String,
    pub mime: String,
    pub kind: AttachmentKind,
    /// Image/PDF bytes (images possibly downscaled and re-encoded).
    pub bytes: Vec<u8>,
    /// Injected text content for `Text` attachments.
    pub text: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub resized: bool,
}

impl PreparedAttachment {
    pub fn meta(&self) -> crate::chat::AttachmentMeta {
        crate::chat::AttachmentMeta {
            id: self.id.clone(),
            name: self.name.clone(),
            mime: self.mime.clone(),
            kind: self.kind.as_str().to_owned(),
            size_bytes: self.bytes.len() as u64,
        }
    }
}

/// Classify an attachment from MIME type and file name.
pub fn classify(name: &str, mime: &str) -> Option<AttachmentKind> {
    let mime = mime.to_ascii_lowercase();
    if mime.starts_with("image/") {
        return Some(AttachmentKind::Image);
    }
    if mime == "application/pdf" {
        return Some(AttachmentKind::Pdf);
    }
    if mime.starts_with("text/")
        || matches!(
            mime.as_str(),
            "application/json" | "application/xml" | "application/yaml" | "application/x-yaml"
        )
    {
        return Some(AttachmentKind::Text);
    }
    let extension = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => Some(AttachmentKind::Image),
        "pdf" => Some(AttachmentKind::Pdf),
        "txt" | "md" | "markdown" | "json" | "yaml" | "yml" | "toml" | "csv" | "tsv" | "xml"
        | "html" | "htm" | "css" | "js" | "ts" | "tsx" | "jsx" | "rs" | "py" | "go" | "java"
        | "c" | "h" | "cpp" | "hpp" | "cs" | "sh" | "ps1" | "sql" | "log" | "ini" | "cfg" => {
            Some(AttachmentKind::Text)
        }
        _ => None,
    }
}

/// Guess a MIME type from a file name.
pub fn guess_mime(name: &str) -> String {
    let extension = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "xml" => "application/xml",
        _ => "text/plain",
    }
    .to_owned()
}

/// Check capabilities for a batch and refuse unsupported attachments up front.
pub fn check_capabilities(
    caps: &ModelCapabilities,
    inputs: &[AttachmentInput],
) -> AiResult<Vec<AttachmentKind>> {
    if inputs.len() > MAX_ATTACHMENTS {
        return Err(AiError::Limit(format!(
            "at most {MAX_ATTACHMENTS} attachments are allowed per message"
        )));
    }
    let mut kinds = Vec::new();
    let mut refused = Vec::new();
    for input in inputs {
        if input.bytes.len() > MAX_ATTACHMENT_BYTES {
            refused.push(format!("{} (too large)", input.name));
            continue;
        }
        let Some(kind) = classify(&input.name, &input.mime) else {
            return Err(AiError::Unsupported(format!(
                "{} is not a supported attachment (images, PDF and text files only)",
                input.name
            )));
        };
        let supported = match kind {
            AttachmentKind::Image => caps.images,
            AttachmentKind::Pdf => caps.pdf,
            AttachmentKind::Text => caps.text,
        };
        if !supported {
            let what = match kind {
                AttachmentKind::Image => "images",
                AttachmentKind::Pdf => "PDFs",
                AttachmentKind::Text => "text",
            };
            refused.push(format!(
                "{} ({what} not supported by this model)",
                input.name
            ));
        }
        kinds.push(kind);
    }
    if !refused.is_empty() {
        return Err(AiError::Unsupported(format!(
            "This model cannot accept: {}",
            refused.join(", ")
        )));
    }
    Ok(kinds)
}

/// Validate capabilities and prepare attachments (image downscale, text read).
pub fn prepare_attachments(
    caps: &ModelCapabilities,
    inputs: Vec<AttachmentInput>,
) -> AiResult<Vec<PreparedAttachment>> {
    let kinds = check_capabilities(caps, &inputs)?;
    let mut prepared = Vec::with_capacity(inputs.len());
    for (index, (input, kind)) in inputs.into_iter().zip(kinds).enumerate() {
        let id = format!("att-{index}-{}", input.name.len());
        match kind {
            AttachmentKind::Image => {
                let (bytes, mime, width, height, resized) =
                    downscale_image(&input.bytes, &input.mime)?;
                prepared.push(PreparedAttachment {
                    id,
                    name: input.name,
                    mime,
                    kind,
                    bytes,
                    text: None,
                    width: Some(width),
                    height: Some(height),
                    resized,
                });
            }
            AttachmentKind::Pdf => {
                prepared.push(PreparedAttachment {
                    id,
                    name: input.name,
                    mime: "application/pdf".to_owned(),
                    kind,
                    bytes: input.bytes,
                    text: None,
                    width: None,
                    height: None,
                    resized: false,
                });
            }
            AttachmentKind::Text => {
                let guessed_mime = guess_mime(&input.name);
                let text = String::from_utf8(input.bytes).map_err(|_| {
                    AiError::Unsupported(format!("{} is not valid UTF-8 text", input.name))
                })?;
                let text: String = text.chars().take(MAX_TEXT_CHARS).collect();
                let size = text.len();
                prepared.push(PreparedAttachment {
                    id,
                    name: input.name,
                    mime: if input.mime.is_empty() {
                        guessed_mime
                    } else {
                        input.mime
                    },
                    kind,
                    bytes: text.clone().into_bytes(),
                    text: Some(text),
                    width: None,
                    height: None,
                    resized: false,
                });
                let _ = size;
            }
        }
    }
    Ok(prepared)
}

/// Decode an image, downscale so the longest edge is ≤ `MAX_IMAGE_EDGE`, and
/// re-encode. Images already within bounds are returned unchanged.
pub fn downscale_image(bytes: &[u8], mime: &str) -> AiResult<(Vec<u8>, String, u32, u32, bool)> {
    let decoded = image::load_from_memory(bytes)
        .map_err(|error| AiError::Unsupported(format!("could not decode image: {error}")))?;
    let (width, height) = (decoded.width(), decoded.height());
    if width <= MAX_IMAGE_EDGE && height <= MAX_IMAGE_EDGE {
        let mime = if mime.starts_with("image/") && !mime.is_empty() {
            mime.to_owned()
        } else {
            "image/png".to_owned()
        };
        return Ok((bytes.to_vec(), mime, width, height, false));
    }
    let scale = MAX_IMAGE_EDGE as f32 / width.max(height) as f32;
    let new_width = ((width as f32 * scale).round() as u32).max(1);
    let new_height = ((height as f32 * scale).round() as u32).max(1);
    let resized = decoded.resize_exact(new_width, new_height, FilterType::Lanczos3);
    let mut out = std::io::Cursor::new(Vec::new());
    let encode_png = !mime.eq_ignore_ascii_case("image/jpeg");
    if encode_png {
        resized
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|error| AiError::Unsupported(format!("could not encode image: {error}")))?;
        let bytes = out.into_inner();
        let width = image::GenericImageView::width(&resized);
        let height = image::GenericImageView::height(&resized);
        Ok((bytes, "image/png".to_owned(), width, height, true))
    } else {
        resized
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .map_err(|error| AiError::Unsupported(format!("could not encode image: {error}")))?;
        let bytes = out.into_inner();
        let width = image::GenericImageView::width(&resized);
        let height = image::GenericImageView::height(&resized);
        Ok((bytes, "image/jpeg".to_owned(), width, height, true))
    }
}

/// Base64 payload for data URLs / provider content blocks.
pub fn base64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Build the text block injecting attached text files into the user message.
pub fn text_attachment_block(attachments: &[PreparedAttachment]) -> Option<String> {
    let mut blocks = Vec::new();
    for attachment in attachments {
        if let Some(text) = &attachment.text {
            blocks.push(format!(
                "<attachment name=\"{}\">\n{}\n</attachment>",
                attachment.name.replace('"', "'"),
                text
            ));
        }
    }
    if blocks.is_empty() {
        None
    } else {
        Some(blocks.join("\n\n"))
    }
}

/// Combine typed user text with injected text-file contents.
pub fn compose_user_text(text: &str, attachments: &[PreparedAttachment]) -> String {
    match text_attachment_block(attachments) {
        Some(block) if text.trim().is_empty() => block,
        Some(block) => format!("{text}\n\n{block}"),
        None => text.to_owned(),
    }
}

/// Whether a list contains attachments of a kind.
pub fn has_kind(attachments: &[PreparedAttachment], kind: AttachmentKind) -> bool {
    attachments.iter().any(|attachment| attachment.kind == kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn caps_all() -> ModelCapabilities {
        ModelCapabilities {
            text: true,
            images: true,
            pdf: true,
            tools: true,
            reasoning: true,
            web_search: true,
        }
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn unsupported_kind_refused_up_front() {
        let caps = ModelCapabilities::default();
        let inputs = vec![
            AttachmentInput {
                name: "photo.png".to_owned(),
                mime: "image/png".to_owned(),
                bytes: png(10, 10),
            },
            AttachmentInput {
                name: "doc.pdf".to_owned(),
                mime: "application/pdf".to_owned(),
                bytes: vec![1, 2, 3],
            },
        ];
        let error = prepare_attachments(&caps, inputs).unwrap_err().to_string();
        assert!(error.contains("photo.png"));
        assert!(error.contains("doc.pdf"));
        let mut bin = caps_all();
        bin.text = false;
        let error = prepare_attachments(
            &bin,
            vec![AttachmentInput {
                name: "notes.txt".to_owned(),
                mime: "text/plain".to_owned(),
                bytes: b"hello".to_vec(),
            }],
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("notes.txt"));
        assert!(classify("app.exe", "application/octet-stream").is_none());
    }

    #[test]
    fn large_images_are_downscaled_to_1568_edge() {
        let original = png(3000, 1500);
        let (bytes, mime, width, height, resized) =
            downscale_image(&original, "image/png").unwrap();
        assert!(resized);
        assert_eq!(width, MAX_IMAGE_EDGE);
        assert!(height <= MAX_IMAGE_EDGE);
        assert_eq!(mime, "image/png");
        let decoded = image::load_from_memory(&bytes).unwrap();
        assert_eq!(decoded.width(), MAX_IMAGE_EDGE);
    }

    #[test]
    fn small_images_are_kept_unchanged() {
        let original = png(400, 300);
        let (bytes, _mime, width, height, resized) =
            downscale_image(&original, "image/png").unwrap();
        assert!(!resized);
        assert_eq!((width, height), (400, 300));
        assert_eq!(bytes, original);
    }

    #[test]
    fn text_files_are_injected() {
        let inputs = vec![
            AttachmentInput {
                name: "notes.txt".to_owned(),
                mime: "text/plain".to_owned(),
                bytes: b"hello from file".to_vec(),
            },
            AttachmentInput {
                name: "tiny.png".to_owned(),
                mime: "image/png".to_owned(),
                bytes: png(5, 5),
            },
        ];
        let prepared = prepare_attachments(&caps_all(), inputs).unwrap();
        assert_eq!(prepared.len(), 2);
        let text = compose_user_text("question", &prepared);
        assert!(text.starts_with("question"));
        assert!(text.contains("<attachment name=\"notes.txt\">"));
        assert!(text.contains("hello from file"));
        assert!(has_kind(&prepared, AttachmentKind::Image));
        assert_eq!(prepared[0].meta().kind, "text");
    }

    #[test]
    fn invalid_utf8_text_is_refused() {
        let error = prepare_attachments(
            &caps_all(),
            vec![AttachmentInput {
                name: "bad.txt".to_owned(),
                mime: "text/plain".to_owned(),
                bytes: vec![0xff, 0xfe, 0xfd],
            }],
        )
        .unwrap_err();
        assert!(matches!(error, AiError::Unsupported(_)));
    }
}
