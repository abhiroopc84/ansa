//! Brand logos for installed official extension commands in launcher search.
//!
//! The supplied SVGs are rasterized once at high resolution, then area-downsampled
//! (linear-light, premultiplied alpha via [`rune::downsample_rgba`]) to each target
//! physical pixel size and cached. Drawing a texture at roughly 1 texel per device
//! pixel keeps edges smooth; drawing a raw 256 px surface directly into a ~23 px
//! row slot would make Rune's single bilinear tap skip most texels and alias.
//!
//! GitHub uses the supplied black mark on light UI and white mark on dark UI; the
//! other marks keep their original colours in both themes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use ansa_extensions::ExtensionLogo;
use rune::{Pixels, SvgRasterOptions};

const SOURCE_SIDE: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum LogoAsset {
    Spotify,
    Brew,
    ColorPicker,
    GitHubBlack,
    GitHubWhite,
}

impl LogoAsset {
    fn new(logo: ExtensionLogo, dark: bool) -> Self {
        match logo {
            ExtensionLogo::Spotify => Self::Spotify,
            ExtensionLogo::Brew => Self::Brew,
            ExtensionLogo::ColorPicker => Self::ColorPicker,
            ExtensionLogo::GitHub if dark => Self::GitHubWhite,
            ExtensionLogo::GitHub => Self::GitHubBlack,
        }
    }

    fn bytes(self) -> &'static [u8] {
        match self {
            Self::Spotify => include_bytes!("../assets/extensions/spotify.svg"),
            Self::Brew => include_bytes!("../assets/extensions/homebrew.svg"),
            Self::ColorPicker => include_bytes!("../assets/extensions/color-picker.svg"),
            Self::GitHubBlack => include_bytes!("../assets/extensions/github-black.svg"),
            Self::GitHubWhite => include_bytes!("../assets/extensions/github-white.svg"),
        }
    }
}

struct Source {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

type SourceCache = Mutex<HashMap<LogoAsset, Option<Arc<Source>>>>;
type TargetCache = Mutex<HashMap<(LogoAsset, u32), Option<Arc<Pixels>>>>;

static SOURCES: OnceLock<SourceCache> = OnceLock::new();
static TARGETS: OnceLock<TargetCache> = OnceLock::new();

/// Decoded RGBA pixels for an extension mark, resampled to `target_px` on its
/// longest side (the physical pixel size it will be drawn at) and cached.
pub(crate) fn pixels(logo: ExtensionLogo, dark: bool, target_px: u32) -> Option<Arc<Pixels>> {
    let key = LogoAsset::new(logo, dark);
    let target_px = target_px.clamp(8, SOURCE_SIDE);
    let cache_key = (key, target_px);
    if let Some(hit) = lock(TARGETS.get_or_init(Default::default))
        .get(&cache_key)
        .cloned()
    {
        return hit;
    }
    let computed = source(key).and_then(|source| resample(&source, target_px));
    lock(TARGETS.get_or_init(Default::default))
        .entry(cache_key)
        .or_insert(computed)
        .clone()
}

fn source(key: LogoAsset) -> Option<Arc<Source>> {
    if let Some(hit) = lock(SOURCES.get_or_init(Default::default))
        .get(&key)
        .cloned()
    {
        return hit;
    }
    let computed = render_source(key).map(Arc::new);
    lock(SOURCES.get_or_init(Default::default))
        .entry(key)
        .or_insert(computed)
        .clone()
}

fn render_source(key: LogoAsset) -> Option<Source> {
    let options = SvgRasterOptions::new(SOURCE_SIDE);
    let (width, height, rgba) = rune::svg_rgba_with_options(key.bytes(), &options).ok()?;
    Some(Source {
        width,
        height,
        rgba,
    })
}

fn resample(source: &Source, target_px: u32) -> Option<Arc<Pixels>> {
    let longest = source.width.max(source.height);
    if longest == 0 {
        return None;
    }
    let scale = target_px as f32 / longest as f32;
    let dst_width = ((source.width as f32 * scale).round() as u32).clamp(1, source.width);
    let dst_height = ((source.height as f32 * scale).round() as u32).clamp(1, source.height);
    let rgba = if (dst_width, dst_height) == (source.width, source.height) {
        source.rgba.clone()
    } else {
        rune::downsample_rgba(
            source.width,
            source.height,
            &source.rgba,
            dst_width,
            dst_height,
        )
        .ok()?
    };
    Some(Arc::new(Pixels::from_rgba(dst_width, dst_height, rgba)))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(pixels: &Pixels) -> (u32, u32, Vec<u8>) {
        pixels.to_rgba().expect("rgba pixels")
    }

    #[test]
    fn supplied_logos_render_with_original_colours() {
        let spotify = pixels(ExtensionLogo::Spotify, false, 128).expect("spotify svg");
        let (width, height, spotify) = rgba(&spotify);
        assert_eq!((width, height), (128, 128));
        let (green, dark, wave_cutouts) = spotify.as_chunks::<4>().0.iter().enumerate().fold(
            (0, 0, 0),
            |(green, dark, cutouts), (index, p)| {
                let x = (index as u32 % width) as f32 - 64.0;
                let y = (index as u32 / width) as f32 - 64.0;
                let inside_disc = x * x + y * y < 50.0 * 50.0;
                (
                    green + usize::from(p[3] > 200 && p[1] > 140 && p[0] < 100 && p[2] < 150),
                    dark + usize::from(p[3] > 200 && p[0] < 40 && p[1] < 40 && p[2] < 40),
                    cutouts + usize::from(inside_disc && p[3] < 20),
                )
            },
        );
        assert!(green > 7_000, "spotify green pixels: {green}");
        assert_eq!(dark, 0, "spotify waves must be transparent cut-outs");
        assert!(
            wave_cutouts > 200,
            "spotify transparent wave pixels: {wave_cutouts}"
        );

        let brew = pixels(ExtensionLogo::Brew, false, 128).expect("homebrew svg");
        let (width, height, brew) = rgba(&brew);
        assert_eq!((width, height), (85, 128));
        let (amber, foam, outline) = brew.as_chunks::<4>().0.iter().fold((0, 0, 0), |acc, p| {
            (
                acc.0 + usize::from(p[3] > 200 && p[0] > 180 && p[1] > 110 && p[2] < 130),
                acc.1 + usize::from(p[3] > 200 && p[0] > 180 && p[1] > 180 && p[2] > 180),
                acc.2 + usize::from(p[3] > 200 && p[0] < 40 && p[1] < 40 && p[2] < 40),
            )
        });
        assert!(amber > 1_000, "homebrew amber pixels: {amber}");
        assert!(foam > 500, "homebrew light foam pixels: {foam}");
        assert!(outline > 500, "homebrew dark outline pixels: {outline}");

        let picker = pixels(ExtensionLogo::ColorPicker, false, 128).expect("color picker svg");
        let (width, height, picker) = rgba(&picker);
        assert_eq!((width, height), (128, 128));
        let mut hues = [0usize; 6];
        for p in picker.as_chunks::<4>().0 {
            if p[3] <= 200 {
                continue;
            }
            let (r, g, b) = (p[0] as f32, p[1] as f32, p[2] as f32);
            let (max, min) = (r.max(g).max(b), r.min(g).min(b));
            let delta = max - min;
            if max < 120.0 || delta < 70.0 {
                continue;
            }
            let sector = if max == r {
                ((g - b) / delta).rem_euclid(6.0)
            } else if max == g {
                (b - r) / delta + 2.0
            } else {
                (r - g) / delta + 4.0
            };
            hues[((sector * 60.0) as usize / 60).min(5)] += 1;
        }
        assert!(
            hues.iter().all(|count| *count > 100),
            "color picker hue sectors: {hues:?}"
        );
    }

    #[test]
    fn github_uses_supplied_black_and_white_marks_per_appearance() {
        let black = pixels(ExtensionLogo::GitHub, false, 128).expect("black github svg");
        let white = pixels(ExtensionLogo::GitHub, true, 128).expect("white github svg");
        let (black_dark, black_white) =
            rgba(&black)
                .2
                .as_chunks::<4>()
                .0
                .iter()
                .fold((0, 0), |acc, p| {
                    (
                        acc.0 + usize::from(p[3] > 200 && p[0] < 40 && p[1] < 40 && p[2] < 40),
                        acc.1 + usize::from(p[3] > 200 && p[0] > 230 && p[1] > 230 && p[2] > 230),
                    )
                });
        let (white_dark, white_white) =
            rgba(&white)
                .2
                .as_chunks::<4>()
                .0
                .iter()
                .fold((0, 0), |acc, p| {
                    (
                        acc.0 + usize::from(p[3] > 200 && p[0] < 40 && p[1] < 40 && p[2] < 40),
                        acc.1 + usize::from(p[3] > 200 && p[0] > 230 && p[1] > 230 && p[2] > 230),
                    )
                });
        assert!(
            black_dark > 5_000 && black_white == 0,
            "light UI mark must be black"
        );
        assert!(
            white_white > 5_000 && white_dark == 0,
            "dark UI mark must be white"
        );
    }

    #[test]
    fn target_sizes_are_cached_and_antialiased() {
        let a = pixels(ExtensionLogo::Spotify, false, 23).expect("23 px spotify");
        let b = pixels(ExtensionLogo::Spotify, false, 23).expect("cached 23 px spotify");
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(a.size(), (23, 23));
        let (_, _, rgba) = rgba(&a);
        let coverage = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 8 && p[3] < 247)
            .count();
        assert!(
            coverage > 40,
            "23 px logo needs soft alpha coverage, got {coverage} partial pixels"
        );
        let large = pixels(ExtensionLogo::Spotify, false, 56).expect("56 px spotify");
        assert_eq!(large.size(), (56, 56));
        assert!(!Arc::ptr_eq(&a, &large));
    }
}
