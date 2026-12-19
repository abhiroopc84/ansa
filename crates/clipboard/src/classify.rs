//! Deterministic clipboard content classification.
//!
//! Classification is pure Rust shared logic so search, filters, preview badges
//! and tests agree. Detection is conservative: it validates actual CSS color
//! syntax, email local/domain rules and URL host/TLD shape rather than using
//! loose substring checks.

use serde::{Deserialize, Serialize};

use crate::content::ClipboardContent;
use crate::model::ClipboardFormat;

/// The seven clipboard history filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardFilter {
    /// Every entry.
    All,
    /// Plain textual entries (default text bucket).
    Text,
    /// Captured images.
    Images,
    /// File lists.
    Files,
    /// Text that is exactly one valid CSS color.
    Colors,
    /// Text containing at least one URL.
    Links,
    /// Text containing at least one email address.
    Emails,
}

impl ClipboardFilter {
    /// Menu order.
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Text,
        Self::Images,
        Self::Files,
        Self::Colors,
        Self::Links,
        Self::Emails,
    ];

    /// Human-readable label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Text => "Text",
            Self::Images => "Images",
            Self::Files => "Files",
            Self::Colors => "Colors",
            Self::Links => "Links",
            Self::Emails => "Emails",
        }
    }

    /// Stable identifier for persistence/tests.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Text => "text",
            Self::Images => "images",
            Self::Files => "files",
            Self::Colors => "colors",
            Self::Links => "links",
            Self::Emails => "emails",
        }
    }

    /// Next filter in menu order, wrapping.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::All => Self::Text,
            Self::Text => Self::Images,
            Self::Images => Self::Files,
            Self::Files => Self::Colors,
            Self::Colors => Self::Links,
            Self::Links => Self::Emails,
            Self::Emails => Self::All,
        }
    }

    /// Empty-state hint for this filter.
    #[must_use]
    pub const fn empty_hint(self) -> &'static str {
        match self {
            Self::All => "Copy something in another application to start history.",
            Self::Text => "No text entries yet.",
            Self::Images => "No image entries yet.",
            Self::Files => "No file entries yet.",
            Self::Colors => "No color entries yet.",
            Self::Links => "No link entries yet.",
            Self::Emails => "No email entries yet.",
        }
    }

    /// Whether persisted classification fields satisfy this filter.
    #[must_use]
    pub fn matches(self, format: ClipboardFormat, summary: ClassificationSummary) -> bool {
        match self {
            Self::All => true,
            Self::Images => format == ClipboardFormat::Image,
            Self::Files => format == ClipboardFormat::FileList,
            Self::Text => {
                format == ClipboardFormat::Text && !summary.color && !summary.link && !summary.email
            }
            Self::Colors => format == ClipboardFormat::Text && summary.color,
            Self::Links => format == ClipboardFormat::Text && summary.link,
            Self::Emails => format == ClipboardFormat::Text && summary.email,
        }
    }
}

/// Compact persisted classification flags (no content).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassificationSummary {
    /// Whole text is one valid CSS color.
    #[serde(default)]
    pub color: bool,
    /// Text contains at least one URL.
    #[serde(default)]
    pub link: bool,
    /// Text contains at least one email address.
    #[serde(default)]
    pub email: bool,
}

/// Parsed sRGB swatch with alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RgbaColor {
    /// Red channel.
    pub red: u8,
    /// Green channel.
    pub green: u8,
    /// Blue channel.
    pub blue: u8,
    /// Alpha channel.
    pub alpha: u8,
}

impl RgbaColor {
    /// Uppercase hex `#RRGGBB` or `#RRGGBBAA` for rendering metadata.
    #[must_use]
    pub fn hex(self) -> String {
        if self.alpha == 255 {
            format!("#{:02X}{:02X}{:02X}", self.red, self.green, self.blue)
        } else {
            format!(
                "#{:02X}{:02X}{:02X}{:02X}",
                self.red, self.green, self.blue, self.alpha
            )
        }
    }
}

/// One detected URL with its byte span in the source text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkMatch {
    /// Matched text exactly as it appeared.
    pub url: String,
    /// Start byte offset.
    pub start: usize,
    /// End byte offset (exclusive).
    pub end: usize,
}

impl LinkMatch {
    /// URL suitable for opening in a browser (adds `https://` for scheme-less
    /// `www.`/bare domain matches).
    #[must_use]
    pub fn normalized_url(&self) -> String {
        let lower = self.url.to_ascii_lowercase();
        if lower.contains("://") || lower.starts_with("mailto:") || lower.starts_with("tel:") {
            self.url.clone()
        } else {
            format!("https://{}", self.url)
        }
    }
}

/// One detected email address with its byte span.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailMatch {
    /// Normalized matched address (no surrounding punctuation).
    pub address: String,
    /// Start byte offset.
    pub start: usize,
    /// End byte offset (exclusive).
    pub end: usize,
}

/// Result of classifying text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContentClassification {
    /// Valid CSS color when the whole trimmed text is one color.
    pub color: Option<RgbaColor>,
    /// All URLs found anywhere in the text.
    pub links: Vec<LinkMatch>,
    /// All email addresses found in the text.
    pub emails: Vec<EmailMatch>,
}

impl ContentClassification {
    /// Compact flags for persistence/search.
    #[must_use]
    pub fn summary(&self) -> ClassificationSummary {
        ClassificationSummary {
            color: self.color.is_some(),
            link: !self.links.is_empty(),
            email: !self.emails.is_empty(),
        }
    }

    /// Whether `filter` matches this text.
    #[must_use]
    pub fn matches(&self, filter: ClipboardFilter) -> bool {
        match filter {
            ClipboardFilter::All | ClipboardFilter::Images | ClipboardFilter::Files => true,
            ClipboardFilter::Text => {
                self.color.is_none() && self.links.is_empty() && self.emails.is_empty()
            }
            ClipboardFilter::Colors => self.color.is_some(),
            ClipboardFilter::Links => !self.links.is_empty(),
            ClipboardFilter::Emails => !self.emails.is_empty(),
        }
    }
}

/// Classify decrypted clipboard content.
#[must_use]
pub fn classify_content(content: &ClipboardContent) -> ContentClassification {
    match content {
        ClipboardContent::Text(text) => classify_text(text),
        ClipboardContent::FileList(_) | ClipboardContent::Image { .. } => {
            ContentClassification::default()
        }
    }
}

/// Classify text into color, links and emails.
#[must_use]
pub fn classify_text(text: &str) -> ContentClassification {
    let trimmed = text.trim();
    let color = parse_color(trimmed);
    let emails = extract_emails(text);
    let links = extract_links(text, &emails);
    ContentClassification {
        color,
        links,
        emails,
    }
}

/// Parse a CSS color supported by the clipboard color filter.
///
/// Supported: `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `rgb()`, `rgba()`,
/// `hsl()`, `hsla()` and `oklch()` including alpha and whitespace.
#[must_use]
pub fn parse_color(input: &str) -> Option<RgbaColor> {
    let text = input.trim();
    if text.is_empty() || text.len() > 128 || text.contains('\n') || text.contains('\r') {
        return None;
    }
    if let Some(rest) = text.strip_prefix('#') {
        return parse_hex(rest);
    }
    let lower = text.to_ascii_lowercase();
    let open = lower.find('(')?;
    if !lower.ends_with(')') {
        return None;
    }
    let inner_lower = &lower[open + 1..lower.len() - 1];
    if inner_lower.contains('(') || inner_lower.contains(')') {
        return None;
    }
    let name = lower[..open].trim();
    let inner = &text[open + 1..text.len() - 1];
    match name {
        "rgb" => parse_rgb(inner, false),
        "rgba" => parse_rgb(inner, true),
        "hsl" => parse_hsl(inner, false),
        "hsla" => parse_hsl(inner, true),
        "oklch" => parse_oklch(inner),
        _ => None,
    }
}

fn parse_hex(rest: &str) -> Option<RgbaColor> {
    if !rest.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let hex = |ch: u8| -> u8 {
        match ch {
            b'0'..=b'9' => ch - b'0',
            b'a'..=b'f' => ch - b'a' + 10,
            b'A'..=b'F' => ch - b'A' + 10,
            _ => 0,
        }
    };
    let byte =
        |index: usize| -> u8 { hex(rest.as_bytes()[index]) * 16 + hex(rest.as_bytes()[index + 1]) };
    match rest.len() {
        3 => Some(RgbaColor {
            red: hex(rest.as_bytes()[0]) * 17,
            green: hex(rest.as_bytes()[1]) * 17,
            blue: hex(rest.as_bytes()[2]) * 17,
            alpha: 255,
        }),
        4 => Some(RgbaColor {
            red: hex(rest.as_bytes()[0]) * 17,
            green: hex(rest.as_bytes()[1]) * 17,
            blue: hex(rest.as_bytes()[2]) * 17,
            alpha: hex(rest.as_bytes()[3]) * 17,
        }),
        6 | 8 => Some(RgbaColor {
            red: byte(0),
            green: byte(2),
            blue: byte(4),
            alpha: if rest.len() == 8 { byte(6) } else { 255 },
        }),
        _ => None,
    }
}

fn split_components(inner: &str) -> Option<(Vec<&str>, Option<&str>)> {
    let trimmed = inner.trim();
    if trimmed.is_empty() {
        return None;
    }
    let slash = trimmed.split('/').collect::<Vec<_>>();
    if slash.len() > 2 {
        return None;
    }
    let alpha = slash.get(1).map(|value| value.trim());
    let head = slash[0].trim();
    if let Some(alpha) = alpha
        && alpha.is_empty()
    {
        return None;
    }
    let parts: Vec<&str> = if head.contains(',') {
        if slash.len() > 1 {
            return None;
        }
        let components: Vec<&str> = head.split(',').map(str::trim).collect();
        if components.iter().any(|part| part.is_empty()) {
            return None;
        }
        components
    } else {
        head.split_whitespace().collect()
    };
    if parts.is_empty() {
        return None;
    }
    Some((parts, alpha))
}

fn parse_number(text: &str) -> Option<f64> {
    if text.is_empty() || text.len() > 32 {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    value.is_finite().then_some(value)
}

fn parse_percent(text: &str) -> Option<f64> {
    parse_number(text.strip_suffix('%')?.trim())
}

fn parse_channel(text: &str) -> Option<f64> {
    if let Some(percent) = parse_percent(text) {
        if !(0.0..=100.0).contains(&percent) {
            return None;
        }
        return Some(percent * 255.0 / 100.0);
    }
    let value = parse_number(text)?;
    if (0.0..=255.0).contains(&value) {
        Some(value)
    } else {
        None
    }
}

fn parse_alpha(text: &str) -> Option<u8> {
    let alpha = if let Some(percent) = parse_percent(text) {
        if !(0.0..=100.0).contains(&percent) {
            return None;
        }
        percent / 100.0
    } else {
        let value = parse_number(text)?;
        if (0.0..=1.0).contains(&value) {
            value
        } else {
            return None;
        }
    };
    Some((alpha * 255.0).round().clamp(0.0, 255.0) as u8)
}

fn parse_angle(text: &str) -> Option<f64> {
    let lower = text.trim().to_ascii_lowercase();
    let value = if let Some(value) = lower.strip_suffix("deg") {
        parse_number(value)?
    } else if let Some(value) = lower.strip_suffix("turn") {
        parse_number(value)? * 360.0
    } else if let Some(value) = lower.strip_suffix("rad") {
        parse_number(value)?.to_degrees()
    } else if let Some(value) = lower.strip_suffix("grad") {
        parse_number(value)? * 0.9
    } else {
        parse_number(&lower)?
    };
    Some(value.rem_euclid(360.0))
}

fn parse_rgb(inner: &str, allow_alpha: bool) -> Option<RgbaColor> {
    let (parts, slash_alpha) = split_components(inner)?;
    let alpha_text = if parts.len() == 4 && allow_alpha && slash_alpha.is_none() {
        Some(parts[3])
    } else if parts.len() == 3 && slash_alpha.is_some() {
        slash_alpha
    } else if parts.len() == 3 && slash_alpha.is_none() {
        None
    } else {
        return None;
    };
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let red = parse_channel(parts[0])?.round().clamp(0.0, 255.0) as u8;
    let green = parse_channel(parts[1])?.round().clamp(0.0, 255.0) as u8;
    let blue = parse_channel(parts[2])?.round().clamp(0.0, 255.0) as u8;
    let alpha = match alpha_text {
        Some(text) => parse_alpha(text)?,
        None => 255,
    };
    Some(RgbaColor {
        red,
        green,
        blue,
        alpha,
    })
}

fn parse_hsl(inner: &str, allow_alpha: bool) -> Option<RgbaColor> {
    let (parts, slash_alpha) = split_components(inner)?;
    let alpha_text = if parts.len() == 4 && allow_alpha && slash_alpha.is_none() {
        Some(parts[3])
    } else if parts.len() == 3 && slash_alpha.is_some() {
        slash_alpha
    } else if parts.len() == 3 && slash_alpha.is_none() {
        None
    } else {
        return None;
    };
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let hue = parse_angle(parts[0])?;
    let saturation = parse_percent(parts[1])? / 100.0;
    let lightness = parse_percent(parts[2])? / 100.0;
    if !(0.0..=1.0).contains(&saturation) || !(0.0..=1.0).contains(&lightness) {
        return None;
    }
    let alpha = match alpha_text {
        Some(text) => parse_alpha(text)?,
        None => 255,
    };
    let (red, green, blue) = hsl_to_rgb(hue, saturation, lightness);
    Some(RgbaColor {
        red: (red * 255.0).round().clamp(0.0, 255.0) as u8,
        green: (green * 255.0).round().clamp(0.0, 255.0) as u8,
        blue: (blue * 255.0).round().clamp(0.0, 255.0) as u8,
        alpha,
    })
}

fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> (f64, f64, f64) {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let h = hue / 60.0;
    let x = chroma * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h.floor() as i32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    (r + m, g + m, b + m)
}

fn parse_oklch(inner: &str) -> Option<RgbaColor> {
    let (parts, slash_alpha) = split_components(inner)?;
    let alpha_text = match (parts.len(), slash_alpha) {
        (3, None) => None,
        (3, Some(alpha)) => Some(alpha),
        (4, None) => Some(parts[3]),
        (4, Some(_)) => return None,
        _ => return None,
    };
    let lightness = if let Some(percent) = parse_percent(parts[0]) {
        percent / 100.0
    } else {
        parse_number(parts[0])?
    };
    let chroma = parse_number(parts[1])?;
    let hue = parse_angle(parts[2])?;
    if !(0.0..=1.0).contains(&lightness) || !(0.0..=0.4).contains(&chroma) {
        return None;
    }
    let alpha = match alpha_text {
        Some(text) => parse_alpha(text)?,
        None => 255,
    };
    let (red, green, blue) = oklch_to_srgb(lightness, chroma, hue);
    Some(RgbaColor {
        red: linear_to_srgb_u8(red),
        green: linear_to_srgb_u8(green),
        blue: linear_to_srgb_u8(blue),
        alpha,
    })
}

fn oklch_to_srgb(lightness: f64, chroma: f64, hue_degrees: f64) -> (f64, f64, f64) {
    let hue = hue_degrees.to_radians();
    let a = chroma * hue.cos();
    let b = chroma * hue.sin();
    let l_ = lightness + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = lightness - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = lightness - 0.089_484_177_5 * a - 1.291_485_548_0 * b;
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    (
        4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s,
        -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s,
        -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s,
    )
}

fn linear_to_srgb_u8(value: f64) -> u8 {
    let clamped = value.clamp(0.0, 1.0);
    let encoded = if clamped <= 0.003_130_8 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Extract all email addresses from arbitrary text.
#[must_use]
pub fn extract_emails(text: &str) -> Vec<EmailMatch> {
    let bytes = text.as_bytes();
    let mut emails: Vec<EmailMatch> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'@' {
            index += 1;
            continue;
        }
        let mut start = index;
        while start > 0 && is_local_char(bytes[start - 1]) {
            start -= 1;
        }
        let mut end = index + 1;
        while end < bytes.len() && is_domain_char(bytes[end]) {
            end += 1;
        }
        while end > index + 1 && bytes[end - 1] == b'.' {
            end -= 1;
        }
        if start < index && end > index + 1 {
            let candidate = &text[start..end];
            if valid_email(candidate) {
                let before_ok = start == 0
                    || (!matches!(bytes[start - 1], b'.' | b'_' | b'%' | b'+' | b'-')
                        && !is_ascii_alnum(bytes[start - 1]));
                let after_ok = end >= bytes.len()
                    || (!matches!(bytes[end], b'.' | b'-') && !is_ascii_alnum(bytes[end]));
                if before_ok && after_ok {
                    match emails.last_mut() {
                        Some(last) if last.address == candidate => {}
                        _ => emails.push(EmailMatch {
                            address: candidate.to_owned(),
                            start,
                            end,
                        }),
                    }
                }
            }
        }
        index = end.max(index + 1);
    }
    emails
}

fn is_ascii_alnum(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
}

fn is_local_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'%' | b'+' | b'-')
}

fn is_domain_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-') || byte >= 0x80
}

/// Validate an email address including internationalized domain labels.
#[must_use]
pub fn valid_email(candidate: &str) -> bool {
    let Some((local, domain)) = candidate.rsplit_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || local.len() > 64 || domain.len() > 255 {
        return false;
    }
    if !local.is_ascii()
        || !local.bytes().all(|byte| {
            is_local_char(byte)
                || matches!(
                    byte,
                    b'!' | b'#'
                        | b'$'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'/'
                        | b'='
                        | b'?'
                        | b'^'
                        | b'`'
                        | b'{'
                        | b'|'
                        | b'}'
                        | b'~'
                )
        })
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
    {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    for (index, label) in labels.iter().enumerate() {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        if !label.chars().all(|ch| ch.is_alphanumeric() || ch == '-') {
            return false;
        }
        if index + 1 == labels.len() && !valid_tld(label) {
            return false;
        }
    }
    true
}

fn valid_tld(label: &str) -> bool {
    if label.len() < 2 {
        return false;
    }
    if label.starts_with("xn--") {
        return label.len() >= 5
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    }
    if label.is_ascii() {
        label.len() <= 63 && label.bytes().all(|b| b.is_ascii_alphabetic())
    } else {
        label.chars().all(|ch| ch.is_alphabetic())
    }
}

const COMMON_TLDS: &[&str] = &[
    "com",
    "org",
    "net",
    "edu",
    "gov",
    "mil",
    "int",
    "info",
    "biz",
    "name",
    "pro",
    "aero",
    "coop",
    "museum",
    "jobs",
    "mobi",
    "travel",
    "xxx",
    "app",
    "dev",
    "ai",
    "io",
    "co",
    "me",
    "tv",
    "cc",
    "xyz",
    "online",
    "site",
    "store",
    "tech",
    "cloud",
    "blog",
    "shop",
    "design",
    "email",
    "news",
    "live",
    "life",
    "world",
    "today",
    "space",
    "website",
    "club",
    "team",
    "tools",
    "codes",
    "software",
    "systems",
    "network",
    "digital",
    "studio",
    "agency",
    "media",
    "social",
    "link",
    "page",
    "wiki",
    "zone",
    "center",
    "city",
    "plus",
    "one",
    "run",
    "top",
    "test",
    "example",
    "invalid",
    "localhost",
    "local",
    "lan",
    "internal",
];

fn is_known_tld(label: &str) -> bool {
    let lower = label.to_ascii_lowercase();
    if COMMON_TLDS.contains(&lower.as_str()) {
        return true;
    }
    if lower.starts_with("xn--") && lower.len() >= 5 {
        return true;
    }
    if lower.len() == 2 && lower.bytes().all(|b| b.is_ascii_alphabetic()) {
        return true;
    }
    !label.is_ascii() && label.chars().count() >= 2 && label.chars().all(|ch| ch.is_alphabetic())
}

fn valid_domain(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    let host = host.trim_end_matches('.');
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    for (index, label) in labels.iter().enumerate() {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        if !label.chars().all(|ch| ch.is_alphanumeric() || ch == '-') {
            return false;
        }
        if index + 1 == labels.len() && !is_known_tld(label) {
            return false;
        }
    }
    true
}

fn is_valid_host_for_scheme(host: &str) -> bool {
    let host = host.trim_end_matches('.');
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if host.starts_with('[') && host.ends_with(']') {
        return host.len() > 2;
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        let parts: Vec<&str> = host.split('.').collect();
        return parts.len() == 4
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.parse::<u8>().is_ok());
    }
    valid_domain(host)
}

/// Extract all URLs from arbitrary text.
#[must_use]
pub fn extract_links(text: &str, emails: &[EmailMatch]) -> Vec<LinkMatch> {
    let bytes = text.as_bytes();
    let mut links: Vec<LinkMatch> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if !byte.is_ascii_alphabetic() {
            index += 1;
            continue;
        }
        if index > 0 && (is_ascii_alnum(bytes[index - 1]) || bytes[index - 1] == b'_') {
            index += 1;
            continue;
        }
        let mut colon = index;
        while colon < bytes.len()
            && (bytes[colon].is_ascii_alphanumeric() || matches!(bytes[colon], b'+' | b'-' | b'.'))
        {
            colon += 1;
        }
        if colon < bytes.len() && bytes[colon] == b':' {
            let scheme = text[index..colon].to_ascii_lowercase();
            let rest_start = colon + 1;
            let has_slashes = text[rest_start..].starts_with("//");
            let supported_slashes = matches!(
                scheme.as_str(),
                "http" | "https" | "ftp" | "ftps" | "ws" | "wss" | "git" | "ssh" | "file"
            );
            let supported_bare = matches!(scheme.as_str(), "mailto" | "tel");
            if has_slashes && supported_slashes {
                let host_start = rest_start + 2;
                let end = scan_url_end(text, host_start);
                let raw = &text[index..end];
                let trimmed_end = trim_url_trailing(raw);
                let end = index + trimmed_end;
                let host = text[host_start..end]
                    .split(['/', '?', '#'])
                    .next()
                    .unwrap_or_default();
                let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
                let host = host.split(':').next().unwrap_or(host);
                if end > host_start && (scheme == "file" || is_valid_host_for_scheme(host)) {
                    push_link(&mut links, text, index, end);
                    index = end;
                    continue;
                }
            } else if supported_bare && !has_slashes {
                let end = scan_url_end(text, rest_start);
                let raw = &text[index..end];
                let trimmed = trim_url_trailing(raw);
                let end = index + trimmed;
                let target = &text[rest_start..end];
                if scheme == "mailto" && valid_email(target) {
                    push_link(&mut links, text, index, end);
                    index = end;
                    continue;
                }
                if scheme == "tel" && !target.is_empty() {
                    push_link(&mut links, text, index, end);
                    index = end;
                    continue;
                }
            }
        }
        index = colon.max(index + 1);
    }

    let mut token_start = 0;
    while token_start < bytes.len() {
        if !is_token_start_char(bytes[token_start])
            || (token_start > 0 && is_ascii_alnum(bytes[token_start - 1]))
        {
            token_start += 1;
            continue;
        }
        let mut token_end = token_start;
        while token_end < bytes.len() && !is_url_delimiter(bytes[token_end]) {
            token_end += 1;
        }
        let raw = &text[token_start..token_end];
        let leading = raw
            .bytes()
            .take_while(|b| *b < 0x80 && !b.is_ascii_alphanumeric())
            .count();
        let candidate_start = token_start + leading;
        if candidate_start >= token_end {
            token_start = token_end.max(token_start + 1);
            continue;
        }
        let candidate = &text[candidate_start..token_end];
        let lower = candidate.to_ascii_lowercase();
        if lower.starts_with("www.") {
            let end = candidate_end_slice(text, candidate_start);
            let candidate = &text[candidate_start..end];
            let host = candidate[4..]
                .split(['/', '?', '#'])
                .next()
                .unwrap_or_default()
                .split(':')
                .next()
                .unwrap_or_default();
            let len = trim_url_trailing(candidate);
            let end = candidate_start + len;
            if !inside_any(&links, candidate_start, end)
                && !inside_email(emails, candidate_start, end)
                && valid_domain(&format!("www.{host}"))
            {
                push_link(&mut links, text, candidate_start, end);
            }
        } else if let Some((host, _)) = split_bare_candidate(candidate) {
            let end = candidate_end_slice(text, candidate_start);
            let end = trim_bare_trailing(text, candidate_start, end);
            if end > candidate_start
                && !inside_any(&links, candidate_start, end)
                && !inside_email(emails, candidate_start, end)
                && valid_domain(host)
                && !candidate.contains('@')
                && looks_like_url_candidate(&text[candidate_start..end], host)
            {
                push_link(&mut links, text, candidate_start, end);
            }
        }
        token_start = token_end.max(token_start + 1);
    }

    links.sort_by_key(|link| link.start);
    links.dedup_by(|left, right| left.start == right.start && left.end == right.end);
    links
}

fn is_token_start_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte >= 0x80
}

fn is_url_delimiter(byte: u8) -> bool {
    byte.is_ascii_whitespace() || matches!(byte, b'"' | b'<' | b'>' | b'\'' | b'`' | b'|')
}

fn scan_url_end(text: &str, from: usize) -> usize {
    let bytes = text.as_bytes();
    let mut end = from;
    while end < bytes.len() && !is_url_delimiter(bytes[end]) {
        end += 1;
    }
    end
}

fn trim_url_trailing(raw: &str) -> usize {
    let mut end = raw.len();
    while end > 0 {
        let byte = raw.as_bytes()[end - 1];
        if matches!(byte, b'.' | b',' | b';' | b':' | b'!' | b'?' | b'\'') {
            end -= 1;
        } else if matches!(byte, b')' | b']' | b'}') {
            let open = match byte {
                b')' => b'(',
                b']' => b'[',
                _ => b'{',
            };
            let opens = raw.as_bytes()[..end].iter().filter(|b| **b == open).count();
            let closes = raw.as_bytes()[..end].iter().filter(|b| **b == byte).count();
            if closes > opens {
                end -= 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    end
}

fn candidate_end_slice(text: &str, start: usize) -> usize {
    let bytes = text.as_bytes();
    let mut end = start;
    let mut parens = 0usize;
    let mut brackets = 0usize;
    while end < bytes.len() && !is_url_delimiter(bytes[end]) {
        match bytes[end] {
            b'(' => parens += 1,
            b')' if parens == 0 => break,
            b')' => parens -= 1,
            b'[' => brackets += 1,
            b']' if brackets == 0 => break,
            b']' => brackets -= 1,
            _ => {}
        }
        end += 1;
    }
    end
}

fn trim_bare_trailing(text: &str, start: usize, end: usize) -> usize {
    let mut end = end;
    while end > start {
        let byte = text.as_bytes()[end - 1];
        if matches!(byte, b'.' | b',' | b';' | b':' | b'!' | b'?' | b'\'') {
            end -= 1;
        } else if byte == b')' {
            let opens = text.as_bytes()[start..end]
                .iter()
                .filter(|b| **b == b'(')
                .count();
            let closes = text.as_bytes()[start..end]
                .iter()
                .filter(|b| **b == b')')
                .count();
            if closes > opens {
                end -= 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    end
}

fn split_bare_candidate(candidate: &str) -> Option<(&str, &str)> {
    if candidate.contains('@') {
        return None;
    }
    let end_of_authority = candidate.find(['/', '?', '#']).unwrap_or(candidate.len());
    let authority = &candidate[..end_of_authority];
    if authority.is_empty() {
        return None;
    }
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => host,
        Some((_, _)) => return None,
        None => authority,
    };
    if host.contains(':') || !host.contains('.') {
        return None;
    }
    Some((host, &candidate[end_of_authority..]))
}

fn looks_like_url_candidate(candidate: &str, host: &str) -> bool {
    let first = host.chars().next();
    if !first.is_some_and(|ch| ch.is_alphanumeric()) {
        return false;
    }
    if host.contains("..") && !candidate.contains("..") {
        return false;
    }
    true
}

fn inside_any(links: &[LinkMatch], start: usize, end: usize) -> bool {
    links
        .iter()
        .any(|link| start < link.end && end > link.start)
}

fn inside_email(emails: &[EmailMatch], start: usize, end: usize) -> bool {
    emails
        .iter()
        .any(|email| start < email.end && end > email.start)
}

fn push_link(links: &mut Vec<LinkMatch>, text: &str, start: usize, end: usize) {
    if start >= end || end > text.len() {
        return;
    }
    links.push(LinkMatch {
        url: text[start..end].to_owned(),
        start,
        end,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colors_parse_and_validate() {
        assert_eq!(
            parse_color("#abc"),
            Some(RgbaColor {
                red: 0xaa,
                green: 0xbb,
                blue: 0xcc,
                alpha: 255
            })
        );
        assert_eq!(
            parse_color(" #ABCD "),
            Some(RgbaColor {
                red: 0xaa,
                green: 0xbb,
                blue: 0xcc,
                alpha: 0xdd
            })
        );
        assert_eq!(
            parse_color("#112233"),
            Some(RgbaColor {
                red: 0x11,
                green: 0x22,
                blue: 0x33,
                alpha: 255
            })
        );
        assert_eq!(
            parse_color("#11223344"),
            Some(RgbaColor {
                red: 0x11,
                green: 0x22,
                blue: 0x33,
                alpha: 0x44
            })
        );
        for invalid in ["#12", "#12345", "#gggggg", "#", "abc", "#1234567"] {
            assert_eq!(parse_color(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn rgb_hsl_and_oklch_parse() {
        assert_eq!(
            parse_color("rgb(255, 0, 128)"),
            Some(RgbaColor {
                red: 255,
                green: 0,
                blue: 128,
                alpha: 255
            })
        );
        assert_eq!(
            parse_color("rgba(100%, 0%, 50%, 50%)"),
            Some(RgbaColor {
                red: 255,
                green: 0,
                blue: 128,
                alpha: 128
            })
        );
        assert_eq!(
            parse_color("rgb(255 0 0 / 0.5)"),
            Some(RgbaColor {
                red: 255,
                green: 0,
                blue: 0,
                alpha: 128
            })
        );
        assert_eq!(
            parse_color("hsl(0, 100%, 50%)"),
            Some(RgbaColor {
                red: 255,
                green: 0,
                blue: 0,
                alpha: 255
            })
        );
        assert_eq!(
            parse_color("hsla(120deg, 100%, 25%, 0.25)"),
            Some(RgbaColor {
                red: 0,
                green: 128,
                blue: 0,
                alpha: 64
            })
        );
        let oklch = parse_color("oklch(0.7 0.15 120)").expect("oklch");
        assert!(oklch.green > 100);
        assert!(parse_color("oklch(62.8% 0.2577 29.23 / 50%)").is_some());
        for invalid in [
            "rgb(256, 0, 0)",
            "rgb(1, 2)",
            "hsl(10, 50, 50)",
            "oklch(2 0.1 10)",
            "oklch(0.5 0.9 10)",
            "rgb(1,2,3))",
            "color(display-p3 1 0 0)",
            "not a color",
            "#fff extra",
        ] {
            assert_eq!(parse_color(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn email_detection_validates_and_finds_multiple() {
        let text = "Contact a.b+tag@example.com or ivan@пример.рф, not foo@bar or @nobody.";
        let found = extract_emails(text);
        let addresses: Vec<&str> = found.iter().map(|m| m.address.as_str()).collect();
        assert_eq!(addresses, vec!["a.b+tag@example.com", "ivan@пример.рф"]);
        assert_eq!(&text[found[0].start..found[0].end], "a.b+tag@example.com");
        assert!(valid_email("user@sub.example.co.uk"));
        for invalid in [
            "user@bar",
            "a..b@example.com",
            ".a@example.com",
            "a@-example.com",
            "a@example..com",
            "a@example.c",
            "plain",
        ] {
            assert!(!valid_email(invalid), "{invalid}");
        }
    }

    #[test]
    fn links_are_detected_anywhere_and_trim_trailing_punctuation() {
        let text = "See https://example.com/docs?q=1#frag, and (http://127.0.0.1:8080/a). Also www.example.org/x!";
        let links = extract_links(text, &[]);
        let urls: Vec<&str> = links.iter().map(|m| m.url.as_str()).collect();
        assert_eq!(
            urls,
            vec![
                "https://example.com/docs?q=1#frag",
                "http://127.0.0.1:8080/a",
                "www.example.org/x"
            ]
        );
        assert_eq!(links[2].normalized_url(), "https://www.example.org/x");
    }

    #[test]
    fn bare_domains_and_multiple_links_are_detected() {
        let text = "Visit example.ai or sub.example.co.uk/path and mailto:sales@example.com";
        let emails = extract_emails(text);
        let links = extract_links(text, &emails);
        let urls: Vec<&str> = links.iter().map(|m| m.url.as_str()).collect();
        assert!(urls.contains(&"example.ai"));
        assert!(urls.contains(&"sub.example.co.uk/path"));
        assert!(urls.contains(&"mailto:sales@example.com"));
        assert!(extract_links("Hello world. Version 1.2.3 shipped.", &[]).is_empty());
        let email = "person@example.com";
        let emails = extract_emails(email);
        assert!(extract_links(email, &emails).is_empty());
        let multi = "https://one.dev\nhttps://two.org/path\nthird.io?x=1";
        assert_eq!(extract_links(multi, &[]).len(), 3);
    }

    #[test]
    fn filters_match_expected_buckets() {
        let color = classify_text(" #ff00aa ");
        assert!(color.matches(ClipboardFilter::Colors));
        assert!(!color.matches(ClipboardFilter::Text));
        let link = classify_text("read https://example.com now");
        assert!(link.matches(ClipboardFilter::Links));
        let email = classify_text("mail me at me@example.com");
        assert!(email.matches(ClipboardFilter::Emails));
        let plain = classify_text("just some words");
        assert!(plain.matches(ClipboardFilter::Text));
        assert!(!plain.matches(ClipboardFilter::Links));
        assert!(
            ClipboardFilter::All.matches(ClipboardFormat::Image, ClassificationSummary::default())
        );
        assert!(
            ClipboardFilter::Images
                .matches(ClipboardFormat::Image, ClassificationSummary::default())
        );
        assert!(
            ClipboardFilter::Files
                .matches(ClipboardFormat::FileList, ClassificationSummary::default())
        );
    }
}
