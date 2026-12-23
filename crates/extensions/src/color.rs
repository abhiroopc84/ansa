//! Color Picker: parse CSS-style colors, convert formats, name colors,
//! generate variations and manage saved favorites.

use std::collections::BTreeSet;

use crate::named::CSS_NAMES;
use crate::{
    ExtensionAction, ExtensionOutput, ExtensionResult, ExtensionSecondaryAction, SavedColor,
};

/// A parsed RGB color with 8-bit channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    fn from_u32(value: u32) -> Self {
        Self::new(
            ((value >> 16) & 0xFF) as u8,
            ((value >> 8) & 0xFF) as u8,
            (value & 0xFF) as u8,
        )
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn css_rgb(self) -> String {
        format!("rgb({}, {}, {})", self.r, self.g, self.b)
    }

    pub fn hsl(self) -> Hsl {
        rgb_to_hsl(self)
    }

    pub fn hsv(self) -> Hsv {
        rgb_to_hsv(self)
    }

    pub fn hwb(self) -> Hwb {
        let hsv = self.hsv();
        let min = f64::from(self.r.min(self.g).min(self.b)) / 255.0;
        let max = f64::from(self.r.max(self.g).max(self.b)) / 255.0;
        Hwb {
            h: hsv.h,
            w: min * 100.0,
            b: (1.0 - max) * 100.0,
        }
    }

    pub fn cmyk(self) -> Cmyk {
        let r = f64::from(self.r) / 255.0;
        let g = f64::from(self.g) / 255.0;
        let b = f64::from(self.b) / 255.0;
        let k = 1.0 - r.max(g).max(b);
        if k >= 1.0 - f64::EPSILON {
            return Cmyk {
                c: 0.0,
                m: 0.0,
                y: 0.0,
                k: 100.0,
            };
        }
        Cmyk {
            c: (1.0 - r - k) / (1.0 - k) * 100.0,
            m: (1.0 - g - k) / (1.0 - k) * 100.0,
            y: (1.0 - b - k) / (1.0 - k) * 100.0,
            k: k * 100.0,
        }
    }

    /// OKLCH using the Ottosson OKLab matrices applied to linear sRGB.
    pub fn oklch(self) -> Oklch {
        let linear = |value: u8| {
            let c = f64::from(value) / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let r = linear(self.r);
        let g = linear(self.g);
        let b = linear(self.b);
        let l = 0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b;
        let m = 0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b;
        let s = 0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b;
        let l_ = l.cbrt();
        let m_ = m.cbrt();
        let s_ = s.cbrt();
        let lightness = 0.210_454_255_3 * l_ + 0.793_617_785_0 * m_ - 0.004_072_046_8 * s_;
        let a = 1.977_998_495_1 * l_ - 2.428_592_205_0 * m_ + 0.450_593_709_9 * s_;
        let b = 0.025_904_037_1 * l_ + 0.782_771_766_2 * m_ - 0.808_675_766_0 * s_;
        let chroma = (a * a + b * b).sqrt();
        let hue = if chroma < 0.000_2 {
            0.0
        } else {
            b.atan2(a).to_degrees().rem_euclid(360.0)
        };
        Oklch {
            l: lightness,
            c: chroma,
            h: hue,
        }
    }

    pub fn relative_luminance(self) -> f64 {
        let channel = |value: u8| {
            let c = f64::from(value) / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(self.r) + 0.7152 * channel(self.g) + 0.0722 * channel(self.b)
    }

    pub fn contrast_with(self, other: Self) -> f64 {
        let a = self.relative_luminance();
        let b = other.relative_luminance();
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    pub fn css_hsl(self) -> String {
        let hsl = self.hsl();
        format!(
            "hsl({}, {:.0}%, {:.0}%)",
            hsl.h.round() as u16 % 360,
            hsl.s,
            hsl.l
        )
    }

    pub fn css_hsv(self) -> String {
        let hsv = self.hsv();
        format!(
            "hsv({}, {:.0}%, {:.0}%)",
            hsv.h.round() as u16 % 360,
            hsv.s,
            hsv.v
        )
    }

    pub fn css_hwb(self) -> String {
        let hwb = self.hwb();
        format!(
            "hwb({}, {:.0}%, {:.0}%)",
            hwb.h.round() as u16 % 360,
            hwb.w,
            hwb.b
        )
    }

    pub fn css_cmyk(self) -> String {
        let cmyk = self.cmyk();
        format!(
            "cmyk({:.0}%, {:.0}%, {:.0}%, {:.0}%)",
            cmyk.c, cmyk.m, cmyk.y, cmyk.k
        )
    }

    pub fn css_oklch(self) -> String {
        let oklch = self.oklch();
        format!(
            "oklch({:.1}% {:.3} {:.1})",
            oklch.l * 100.0,
            oklch.c,
            oklch.h
        )
    }
}

/// Hue in degrees `[0, 360)`; saturation and lightness in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsl {
    pub h: f64,
    pub s: f64,
    pub l: f64,
}

/// Hue in degrees `[0, 360)`; saturation and value in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}

/// Hue in degrees `[0, 360)`; whiteness and blackness in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hwb {
    pub h: f64,
    pub w: f64,
    pub b: f64,
}

/// Cyan, magenta, yellow and key in percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cmyk {
    pub c: f64,
    pub m: f64,
    pub y: f64,
    pub k: f64,
}

/// Perceptual lightness `[0, 1]`, chroma and hue in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

fn rgb_to_hsl(rgb: Rgb) -> Hsl {
    let r = f64::from(rgb.r) / 255.0;
    let g = f64::from(rgb.g) / 255.0;
    let b = f64::from(rgb.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let l = (max + min) / 2.0;
    if delta.abs() < f64::EPSILON {
        return Hsl {
            h: 0.0,
            s: 0.0,
            l: l * 100.0,
        };
    }
    let s = delta / (1.0 - (2.0 * l - 1.0).abs());
    let h = hue(max, min, delta, r, g, b);
    Hsl {
        h,
        s: s * 100.0,
        l: l * 100.0,
    }
}

fn hue(max: f64, min: f64, delta: f64, r: f64, g: f64, b: f64) -> f64 {
    let _ = min;
    let h = if (max - r).abs() < f64::EPSILON {
        ((g - b) / delta).rem_euclid(6.0)
    } else if (max - g).abs() < f64::EPSILON {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    (h * 60.0).rem_euclid(360.0)
}

fn rgb_to_hsv(rgb: Rgb) -> Hsv {
    let r = f64::from(rgb.r) / 255.0;
    let g = f64::from(rgb.g) / 255.0;
    let b = f64::from(rgb.b) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let s = if max <= f64::EPSILON {
        0.0
    } else {
        delta / max
    };
    let h = if delta.abs() < f64::EPSILON {
        0.0
    } else {
        hue(max, min, delta, r, g, b)
    };
    Hsv {
        h,
        s: s * 100.0,
        v: max * 100.0,
    }
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> Rgb {
    let h = h.rem_euclid(360.0) / 360.0;
    let s = (s / 100.0).clamp(0.0, 1.0);
    let l = (l / 100.0).clamp(0.0, 1.0);
    if s <= f64::EPSILON {
        let value = (l * 255.0).round() as u8;
        return Rgb::new(value, value, value);
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |mut t: f64| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let value = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (value * 255.0).round().clamp(0.0, 255.0) as u8
    };
    Rgb::new(channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0))
}

fn parse_channel(value: &str) -> Result<u8, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("Missing RGB channel.".to_owned());
    }
    if let Some(percent) = value.strip_suffix('%') {
        let number: f64 = percent
            .parse()
            .map_err(|_| "RGB percentages must be numbers.".to_owned())?;
        if !(0.0..=100.0).contains(&number) {
            return Err("RGB percentages must be between 0% and 100%.".to_owned());
        }
        return Ok((number / 100.0 * 255.0).round() as u8);
    }
    let number: f64 = value
        .parse()
        .map_err(|_| "RGB channels must be numbers.".to_owned())?;
    if !(0.0..=255.0).contains(&number) {
        return Err("RGB channels must be between 0 and 255.".to_owned());
    }
    Ok(number.round() as u8)
}

fn parse_percent(value: &str) -> Result<f64, String> {
    let value = value.trim();
    let number = value.strip_suffix('%').unwrap_or(value);
    let number: f64 = number
        .parse()
        .map_err(|_| "Percentages must be numbers.".to_owned())?;
    if !(0.0..=100.0).contains(&number) {
        return Err("Percentages must be between 0% and 100%.".to_owned());
    }
    Ok(number)
}

fn function_arguments<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let body = input.strip_prefix(prefix)?.strip_suffix(')')?;
    Some(body.trim())
}

fn split_components(body: &str) -> Vec<&str> {
    let before_alpha = body.split('/').next().unwrap_or(body);
    before_alpha
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|token| !token.is_empty())
        .collect()
}

fn parse_function(input: &str) -> Option<Result<Rgb, String>> {
    for (name, is_hsl) in [
        ("rgba(", false),
        ("rgb(", false),
        ("hsla(", true),
        ("hsl(", true),
    ] {
        if let Some(body) = function_arguments(input, name) {
            let tokens = split_components(body);
            if tokens.len() < 3 {
                return Some(Err(format!(
                    "{} needs three channel values.",
                    name.trim_end_matches('(')
                )));
            }
            if is_hsl {
                let hue = tokens[0]
                    .trim_end_matches("deg")
                    .parse::<f64>()
                    .map_err(|_| "Hue must be a number of degrees.".to_owned());
                let result = hue.and_then(|hue| {
                    let saturation = parse_percent(tokens[1])?;
                    let lightness = parse_percent(tokens[2])?;
                    Ok(hsl_to_rgb(hue, saturation, lightness))
                });
                return Some(result);
            }
            let result = (|| {
                Ok(Rgb::new(
                    parse_channel(tokens[0])?,
                    parse_channel(tokens[1])?,
                    parse_channel(tokens[2])?,
                ))
            })();
            return Some(result);
        }
    }
    None
}

fn parse_hex(digits: &str) -> Result<Rgb, String> {
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("Hex colors may only contain 0-9 and a-f.".to_owned());
    }
    let pair = |a: u8, b: u8| -> Result<u8, String> {
        let text = [a, b];
        let text = std::str::from_utf8(&text).map_err(|_| "Invalid hex color.".to_owned())?;
        u8::from_str_radix(text, 16).map_err(|_| "Invalid hex color.".to_owned())
    };
    let bytes = digits.as_bytes();
    match bytes.len() {
        3 | 4 => {
            let expand = |c: u8| pair(c, c);
            Ok(Rgb::new(
                expand(bytes[0])?,
                expand(bytes[1])?,
                expand(bytes[2])?,
            ))
        }
        6 | 8 => Ok(Rgb::new(
            pair(bytes[0], bytes[1])?,
            pair(bytes[2], bytes[3])?,
            pair(bytes[4], bytes[5])?,
        )),
        _ => Err("Hex colors need 3, 4, 6 or 8 digits.".to_owned()),
    }
}

/// Parses a CSS-style color. Supported inputs: `#rgb`, `#rgba`, `#rrggbb`,
/// `#rrggbbaa`, bare 3/6-digit hex, `rgb()`/`rgba()`, `hsl()`/`hsla()`,
/// and all 148 CSS color names. Alpha is accepted but ignored.
pub fn parse_color(input: &str) -> Result<Rgb, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Enter a color like #ff6600, rgb(255, 102, 0) or tomato.".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(result) = parse_function(&lower) {
        return result;
    }
    if let Some(digits) = lower.strip_prefix('#') {
        return parse_hex(digits);
    }
    if matches!(lower.len(), 3 | 6)
        && lower.bytes().all(|byte| byte.is_ascii_hexdigit())
        && (lower.len() == 6 || !CSS_NAMES.iter().any(|(name, _)| *name == lower))
    {
        return parse_hex(&lower);
    }
    if let Some((_, value)) = CSS_NAMES.iter().find(|(name, _)| *name == lower) {
        return Ok(Rgb::from_u32(*value));
    }
    Err(format!(
        "“{}” is not a color. Try #ff6600, rgb(255, 102, 0), hsl(24, 100%, 50%) or tomato.",
        crate::templates::truncate_chars(trimmed, 32)
    ))
}

/// Finds the closest CSS named color (weighted RGB distance). Returns the
/// lowercase name and the distance; exact matches return distance `0.0`.
pub fn nearest_name(rgb: Rgb) -> (&'static str, f64) {
    let mut best_name = "black";
    let mut best_distance = f64::MAX;
    for (name, value) in CSS_NAMES {
        let other = Rgb::from_u32(*value);
        let dr = f64::from(rgb.r) - f64::from(other.r);
        let dg = f64::from(rgb.g) - f64::from(other.g);
        let db = f64::from(rgb.b) - f64::from(other.b);
        let distance = (2.0 * dr * dr + 4.0 * dg * dg + 3.0 * db * db).sqrt();
        if distance < best_distance - 1e-9 {
            best_distance = distance;
            best_name = name;
        }
    }
    (best_name, best_distance)
}

/// Formats a CSS color name for display ("rebeccapurple" → "Rebeccapurple").
pub fn display_color_name(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

const PRESETS: &[(&str, &str)] = &[
    ("#FF3B30", "Red"),
    ("#FF9500", "Orange"),
    ("#FFCC00", "Yellow"),
    ("#34C759", "Green"),
    ("#007AFF", "Blue"),
    ("#5856D6", "Indigo"),
    ("#AF52DE", "Purple"),
    ("#FF2D55", "Pink"),
];

fn detail_for(rgb: Rgb) -> String {
    let hsl = rgb.hsl();
    let hsv = rgb.hsv();
    let hwb = rgb.hwb();
    let cmyk = rgb.cmyk();
    let oklch = rgb.oklch();
    format!(
        "RGB {} · {} · {}\nHSL {:.0}° · {:.0}% · {:.0}%\nHSV {:.0}° · {:.0}% · {:.0}%\nHWB {:.0}° · {:.0}% · {:.0}%\nCMYK {:.0}% · {:.0}% · {:.0}% · {:.0}%\nOKLCH {:.1}% · {:.3} · {:.1}\nContrast on white {:.2}:1 · on black {:.2}:1",
        rgb.r,
        rgb.g,
        rgb.b,
        hsl.h.round() as u16 % 360,
        hsl.s,
        hsl.l,
        hsv.h.round() as u16 % 360,
        hsv.s,
        hsv.v,
        hwb.h.round() as u16 % 360,
        hwb.w,
        hwb.b,
        cmyk.c,
        cmyk.m,
        cmyk.y,
        cmyk.k,
        oklch.l * 100.0,
        oklch.c,
        oklch.h,
        rgb.contrast_with(Rgb::new(255, 255, 255)),
        rgb.contrast_with(Rgb::new(0, 0, 0)),
    )
}

fn is_saved(saved: &[SavedColor], hex: &str) -> bool {
    saved
        .iter()
        .any(|color| color.hex.eq_ignore_ascii_case(hex))
}

fn save_secondary(rgb: Rgb, saved: &[SavedColor]) -> ExtensionSecondaryAction {
    let hex = rgb.hex();
    let name = display_color_name(nearest_name(rgb).0);
    ExtensionSecondaryAction::new(
        if is_saved(saved, &hex) {
            "Remove from Favorites"
        } else {
            "Save Color"
        },
        ExtensionAction::SaveColor { hex, name },
    )
}

#[allow(clippy::too_many_arguments)]
fn color_row(
    id: impl Into<String>,
    title: impl Into<String>,
    subtitle: impl Into<String>,
    badge: &str,
    section: &str,
    text: String,
    rgb: Rgb,
    detail: String,
    saved: &[SavedColor],
) -> ExtensionResult {
    ExtensionResult {
        id: id.into(),
        title: title.into(),
        subtitle: subtitle.into(),
        badge: badge.to_owned(),
        detail,
        target: text.clone(),
        swatch: Some([rgb.r, rgb.g, rgb.b]),
        section: Some(section.to_owned()),
        action: ExtensionAction::Copy { text },
        secondary_actions: vec![save_secondary(rgb, saved)],
    }
}

fn preset_rows(saved: &[SavedColor]) -> Vec<ExtensionResult> {
    let mut rows: Vec<ExtensionResult> = saved
        .iter()
        .map(|color| {
            let rgb = parse_color(&color.hex).unwrap_or(Rgb::new(0, 0, 0));
            let name = if color.name.is_empty() {
                display_color_name(nearest_name(rgb).0)
            } else {
                color.name.clone()
            };
            color_row(
                format!("saved-{}", color.hex.trim_start_matches('#')),
                color.hex.clone(),
                format!("{name} · Saved color · Copy hex code"),
                "SAVED",
                "Saved Colors",
                color.hex.clone(),
                rgb,
                detail_for(rgb),
                saved,
            )
        })
        .collect();
    for (hex, name) in PRESETS {
        let rgb = parse_color(hex).expect("preset colors are valid");
        rows.push(color_row(
            format!("preset-{}", name.to_ascii_lowercase()),
            *hex,
            format!("{name} · Preset · Copy hex code"),
            "PRESET",
            "Presets",
            (*hex).to_owned(),
            rgb,
            detail_for(rgb),
            saved,
        ));
    }
    rows
}

fn convert_rows(rgb: Rgb, saved: &[SavedColor]) -> Vec<ExtensionResult> {
    let hex = rgb.hex();
    let detail = detail_for(rgb);
    let mut rows = Vec::new();
    let mut push_copy = |id: &str, title: String, subtitle: &str, badge: &str, text: String| {
        rows.push(color_row(
            id,
            title,
            subtitle,
            badge,
            "Formats",
            text,
            rgb,
            detail.clone(),
            saved,
        ));
    };
    push_copy(
        "hex",
        hex.clone(),
        "HEX · Copy hex code",
        "HEX",
        hex.clone(),
    );
    let css_rgb = rgb.css_rgb();
    push_copy(
        "rgb",
        css_rgb.clone(),
        "RGB · Copy CSS rgb()",
        "RGB",
        css_rgb,
    );
    let css_hsl = rgb.css_hsl();
    push_copy(
        "hsl",
        css_hsl.clone(),
        "HSL · Copy CSS hsl()",
        "HSL",
        css_hsl,
    );
    let css_hsv = rgb.css_hsv();
    push_copy(
        "hsv",
        css_hsv.clone(),
        "HSV · Copy CSS hsv()",
        "HSV",
        css_hsv,
    );
    let css_hwb = rgb.css_hwb();
    push_copy(
        "hwb",
        css_hwb.clone(),
        "HWB · Copy CSS hwb()",
        "HWB",
        css_hwb,
    );
    let css_cmyk = rgb.css_cmyk();
    push_copy(
        "cmyk",
        css_cmyk.clone(),
        "CMYK · Copy CSS cmyk()",
        "CMYK",
        css_cmyk,
    );
    let css_oklch = rgb.css_oklch();
    push_copy(
        "oklch",
        css_oklch.clone(),
        "OKLCH · Copy CSS oklch()",
        "OKLCH",
        css_oklch,
    );

    let (name, distance) = nearest_name(rgb);
    let display_name = display_color_name(name);
    rows.push(color_row(
        "name",
        display_name.clone(),
        if distance < 1e-9 {
            "CSS named color · Copy name"
        } else {
            "Closest CSS color name · Copy name"
        },
        "NAME",
        "Name",
        display_name,
        rgb,
        detail.clone(),
        saved,
    ));

    let base = rgb.hsl();
    let mut seen = BTreeSet::from([hex]);
    let mut push_variation = |id: &str, subtitle: &str, badge: &str, varied: Rgb| {
        let variant_hex = varied.hex();
        if !seen.insert(variant_hex.clone()) {
            return;
        }
        rows.push(color_row(
            id,
            variant_hex.clone(),
            subtitle.to_owned(),
            badge,
            "Variations",
            variant_hex,
            varied,
            detail_for(varied),
            saved,
        ));
    };
    for (id, label, delta) in [
        ("tint-10", "Lighter 10%", 10.0),
        ("tint-20", "Lighter 20%", 20.0),
        ("tint-30", "Lighter 30%", 30.0),
        ("shade-10", "Darker 10%", -10.0),
        ("shade-20", "Darker 20%", -20.0),
        ("shade-30", "Darker 30%", -30.0),
    ] {
        let varied = hsl_to_rgb(base.h, base.s, (base.l + delta).clamp(0.0, 100.0));
        push_variation(
            id,
            &format!("{label} · Copy hex code"),
            if delta > 0.0 { "TINT" } else { "SHADE" },
            varied,
        );
    }
    let complement = hsl_to_rgb((base.h + 180.0).rem_euclid(360.0), base.s, base.l);
    push_variation(
        "complement",
        "Complementary color · Copy hex code",
        "COMP",
        complement,
    );
    rows
}

/// Runs the Color Picker for `input`. An empty query shows saved favorites and
/// a preset palette; a valid color shows formats, its name and variations.
pub fn query(input: &str, saved: &[SavedColor]) -> ExtensionOutput {
    let input = input.trim();
    if input.is_empty() {
        return ExtensionOutput {
            results: preset_rows(saved),
            notice: Some(
                "Type a color after “color ”: #ff6600, rgb(255, 102, 0), hsl(24, 100%, 50%) or tomato. Ctrl K saves colors."
                    .to_owned(),
            ),
        };
    }
    match parse_color(input) {
        Ok(rgb) => ExtensionOutput {
            results: convert_rows(rgb, saved),
            notice: None,
        },
        Err(message) => ExtensionOutput {
            results: Vec::new(),
            notice: Some(message),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<SavedColor> {
        vec![SavedColor {
            hex: "#FF6600".to_owned(),
            name: "Orange".to_owned(),
        }]
    }

    #[test]
    fn parses_hex_rgb_hsl_and_all_css_names() {
        let orange = Rgb::new(255, 102, 0);
        assert_eq!(parse_color("#ff6600").unwrap(), orange);
        assert_eq!(parse_color("#F60").unwrap(), orange);
        assert_eq!(parse_color("ff6600").unwrap(), orange);
        assert_eq!(parse_color("rgb(255, 102, 0)").unwrap(), orange);
        assert_eq!(parse_color("rgb(255 102 0)").unwrap(), orange);
        assert_eq!(parse_color("rgba(255, 102, 0, 0.5)").unwrap(), orange);
        assert_eq!(parse_color("rgb(100% 40% 0%)").unwrap(), orange);
        assert_eq!(parse_color("hsl(24, 100%, 50%)").unwrap(), orange);
        assert_eq!(parse_color("hsl(24 100% 50%)").unwrap(), orange);
        assert_eq!(parse_color("hsla(24, 100%, 50%, 0.5)").unwrap(), orange);
        assert_eq!(parse_color("tomato").unwrap(), Rgb::new(255, 99, 71));
        assert_eq!(
            parse_color("REBECCAPURPLE").unwrap(),
            Rgb::new(102, 51, 153)
        );
        assert_eq!(
            parse_color("#11223344").unwrap(),
            Rgb::new(0x11, 0x22, 0x33)
        );
        assert_eq!(CSS_NAMES.len(), 148);
        for (name, value) in CSS_NAMES {
            assert_eq!(parse_color(name).unwrap(), Rgb::from_u32(*value), "{name}");
        }
    }

    #[test]
    fn rejects_invalid_colors_with_helpful_messages() {
        for input in [
            "",
            "#12",
            "#gggggg",
            "rgb(256, 0, 0)",
            "rgb(1, 2)",
            "hsl(10, 200%, 50%)",
            "not-a-color",
            "1234567",
        ] {
            assert!(parse_color(input).is_err(), "{input}");
        }
    }

    #[test]
    fn formats_round_trip() {
        let orange = Rgb::new(255, 102, 0);
        assert_eq!(orange.hex(), "#FF6600");
        assert_eq!(orange.css_rgb(), "rgb(255, 102, 0)");
        assert_eq!(orange.css_hsl(), "hsl(24, 100%, 50%)");
        assert_eq!(orange.css_hsv(), "hsv(24, 100%, 100%)");
        assert_eq!(orange.css_hwb(), "hwb(24, 0%, 0%)");
        assert_eq!(orange.css_cmyk(), "cmyk(0%, 60%, 100%, 0%)");
        assert_eq!(orange.css_oklch(), "oklch(69.6% 0.204 43.5)");
        for rgb in [
            Rgb::new(0, 0, 0),
            Rgb::new(255, 255, 255),
            Rgb::new(10, 200, 30),
            Rgb::new(88, 12, 250),
        ] {
            let hsl = rgb.hsl();
            assert_eq!(hsl_to_rgb(hsl.h, hsl.s, hsl.l), rgb);
        }
    }

    #[test]
    fn converts_known_reference_colors() {
        // sRGB red in OKLCH is approximately L 0.628, C 0.258, H 29.2.
        let red = Rgb::new(255, 0, 0);
        let oklch = red.oklch();
        assert!((oklch.l - 0.627_96).abs() < 0.002);
        assert!((oklch.c - 0.257_68).abs() < 0.002);
        assert!((oklch.h - 29.23).abs() < 0.2);
        let white = Rgb::new(255, 255, 255);
        assert!((white.oklch().l - 1.0).abs() < 0.001);
        assert!((white.oklch().c).abs() < 0.001);
        assert_eq!(Rgb::new(0, 0, 0).cmyk().k, 100.0);
        assert_eq!(Rgb::new(255, 0, 0).cmyk().c, 0.0);
        assert_eq!(Rgb::new(255, 0, 0).cmyk().m, 100.0);
    }

    #[test]
    fn names_colors_exactly_and_approximately() {
        assert_eq!(nearest_name(Rgb::new(255, 99, 71)).0, "tomato");
        assert_eq!(nearest_name(Rgb::new(255, 0, 0)).0, "red");
        assert_eq!(display_color_name("rebeccapurple"), "Rebeccapurple");
        // A near-red is still named red even though it is not an exact match.
        let (name, distance) = nearest_name(Rgb::new(250, 10, 10));
        assert_eq!(name, "red");
        assert!(distance > 0.0);
    }

    #[test]
    fn contrast_ratios_match_reference_values() {
        let white = Rgb::new(255, 255, 255);
        let black = Rgb::new(0, 0, 0);
        assert!((white.contrast_with(black) - 21.0).abs() < 0.01);
        assert!((white.contrast_with(white) - 1.0).abs() < 0.01);
    }

    #[test]
    fn query_returns_formats_name_variations_and_save_action() {
        let saved = samples();
        let output = query("#ff6600", &saved);
        assert!(output.notice.is_none());
        let hex = &output.results[0];
        assert_eq!(hex.title, "#FF6600");
        assert_eq!(hex.badge, "HEX");
        assert_eq!(hex.section.as_deref(), Some("Formats"));
        assert_eq!(hex.swatch, Some([255, 102, 0]));
        assert_eq!(
            hex.action,
            ExtensionAction::Copy {
                text: "#FF6600".to_owned()
            }
        );
        assert_eq!(hex.secondary_actions[0].label, "Remove from Favorites");
        assert!(output.results.iter().any(|row| row.badge == "OKLCH"));
        assert!(output.results.iter().any(|row| row.badge == "CMYK"));
        let expected_name = display_color_name(nearest_name(Rgb::new(255, 102, 0)).0);
        assert!(
            output
                .results
                .iter()
                .any(|row| row.badge == "NAME" && row.title == expected_name)
        );
        let tomato = query("tomato", &[]);
        assert!(tomato.results.iter().any(|row| row.title == "Tomato"));
        assert!(output.results.iter().any(|row| row.badge == "COMP"));
        assert!(output.results.iter().any(|row| row.badge == "TINT"));
        let not_saved = query("#123456", &[]);
        assert_eq!(
            not_saved.results[0].secondary_actions[0].label,
            "Save Color"
        );

        let empty = query("", &saved);
        assert_eq!(empty.results[0].section.as_deref(), Some("Saved Colors"));
        assert_eq!(empty.results[0].title, "#FF6600");
        assert!(
            empty
                .results
                .iter()
                .any(|row| row.section.as_deref() == Some("Presets"))
        );
        let bad = query("rgb(999, 0, 0)", &saved);
        assert!(bad.results.is_empty());
        assert!(bad.notice.unwrap().contains("between 0 and 255"));
    }
}
