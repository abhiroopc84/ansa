use std::{
    borrow::Cow,
    ops::Range,
    path::{Path, PathBuf},
};

use ansa_ui_components::Theme;
use gpui::{
    AnyElement, App, Asset, AssetSource, Bounds, Div, FontWeight, HighlightStyle, Hsla, Pixels,
    Point, SharedString, StyledImage, StyledText, UniformListDecoration, Window, div, img,
    prelude::*, px, rgb, svg,
};

pub(crate) const CORNER_RADIUS: f32 = 16.;

#[cfg(target_os = "windows")]
pub(crate) fn with_launcher_shadow(panel: Div, text: Hsla) -> Div {
    div()
        .size_full()
        .relative()
        .p(px(ansa_platform_windows::LAUNCHER_SHADOW_INSET))
        .child(
            gpui::canvas(
                |_, _, _| (),
                |bounds, (), window, _| {
                    let inset = px(ansa_platform_windows::LAUNCHER_SHADOW_INSET);
                    let panel = bounds.dilate(-inset);
                    // Cumulative, fading outlines share one inner boundary.
                    // A filled box shadow sits under the translucent panel and
                    // occludes the Windows host-backdrop brush in its interior.
                    for layer in (1..=16).rev() {
                        let spread = px(layer as f32);
                        let falloff = 1. - (layer - 1) as f32 / 16.;
                        window.paint_quad(gpui::quad(
                            panel.dilate(spread),
                            px(CORNER_RADIUS) + spread,
                            gpui::transparent_black(),
                            spread,
                            gpui::black().opacity(0.022 * falloff),
                            gpui::BorderStyle::default(),
                        ));
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .child(
            panel
                // Low contrast rim on the same quad: a black shadow alone
                // cannot separate the panel from near-black wallpaper.
                .border_1()
                .border_color(text.opacity(0.09)),
        )
}

pub(crate) const ROW_HEIGHT: f32 = 40.;
/// Two-line result rows (title plus operation metadata).
pub(crate) const ROW_HEIGHT_METADATA: f32 = 46.;
/// Inset of the list's scrollbar from the content edge.
const SCROLLBAR_INSET: f32 = 2.;
const SCROLLBAR_WIDTH: f32 = 4.;
pub(crate) const SANS: &str = "Geist";
pub(crate) const SERIF: &str = "Geist Serif";
pub(crate) const MONO: &str = "Geist Mono";
/// Pixel display face used for the ANSA `>>` mark.
pub(crate) const LOGO: &str = "Micro 5";
/// The ANSA mark itself: a text glyph in [`LOGO`], not an SVG.
pub(crate) const LOGO_MARK: &str = ">>";

pub(crate) fn register_fonts(cx: &App) -> gpui::Result<()> {
    let fonts: [&[u8]; 7] = [
        include_bytes!("../assets/fonts/Geist-Regular.ttf"),
        include_bytes!("../assets/fonts/Geist-Medium.ttf"),
        include_bytes!("../assets/fonts/Geist-SemiBold.ttf"),
        include_bytes!("../assets/fonts/GeistMono-Regular.ttf"),
        include_bytes!("../assets/fonts/GeistMono-Medium.ttf"),
        include_bytes!("../assets/fonts/GeistSerif-Regular.ttf"),
        include_bytes!("../assets/fonts/Micro5-Regular.ttf"),
    ];
    cx.text_system()
        .add_fonts(fonts.into_iter().map(Cow::Borrowed).collect())
}

#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub(crate) theme: Theme,
    pub(crate) subtle: Hsla,
    pub(crate) line: Hsla,
    pub(crate) hover: Hsla,
    pub(crate) footer: Hsla,
    pub(crate) key: Hsla,
    pub(crate) accent_text: Hsla,
    pub(crate) scrollbar: Hsla,
    pub(crate) field: Hsla,
    pub(crate) focus_border: Hsla,
}

impl Palette {
    pub(crate) fn new(light: bool) -> Self {
        // Both IBM Carbon variants come from the supplied Oxocarbon theme.
        // Use the brighter/darker Carbon blue where an accent is small text.
        let (theme, subtle, hover) = if light {
            (Theme::light(), 0x525252, 0xe8e8e8)
        } else {
            (Theme::dark(), 0xa8a8a8, 0x353535)
        };
        Self {
            theme,
            subtle: rgb(subtle).into(),
            line: theme.border,
            hover: rgb(hover).into(),
            footer: theme.surface,
            key: theme.surface_raised,
            // Monotone: emphasised text is the primary text colour.
            accent_text: theme.text,
            // Derived from the text colour, not a fixed grey: a 4 px bar has to
            // read against the panel in both themes and over any backdrop.
            scrollbar: theme.text.opacity(0.22),
            field: theme.surface,
            focus_border: theme.accent,
        }
    }

    /// Palette for a launcher window, with glass-specific hairlines.
    ///
    /// In glass mode the panel tint is translucent, so a fixed grey border can
    /// disappear against the application behind it. Everything that draws a
    /// hairline (separators, panel and keycap borders, scrollbar thumb) is
    /// derived from the theme's own text colour, which always contrasts with the
    /// panel it is painted on, whatever the desktop shows through.
    pub(crate) fn for_window(light: bool, glass: bool) -> Self {
        let mut palette = Self::new(light);
        if !glass {
            return palette;
        }
        palette.theme.muted_text = palette.theme.glass_muted_text();
        palette.subtle = palette.theme.muted_text;
        palette.theme.border = palette.theme.text.opacity(0.24);
        palette.line = palette.theme.text.opacity(0.28);
        palette.scrollbar = palette.theme.text.opacity(0.26);
        palette.key = palette.theme.text.opacity(0.07);
        palette.hover = palette.theme.text.opacity(0.09);
        palette
    }

    pub(crate) fn collection(light: bool) -> Self {
        let mut palette = Self::new(light);
        if light {
            palette.field = rgb(0xf8f8f8).into();
            palette.focus_border = rgb(0x77777f).into();
        } else {
            palette.theme.background = rgb(0x191919).into();
            palette.theme.surface = rgb(0x202020).into();
            palette.theme.surface_raised = rgb(0x2b2b2b).into();
            palette.theme.text = rgb(0xf2f2f2).into();
            palette.theme.muted_text = rgb(0x98989f).into();
            palette.theme.border = rgb(0x3a3a3a).into();
            palette.subtle = rgb(0xa1a1aa).into();
            palette.line = palette.theme.border;
            palette.footer = palette.theme.surface;
            palette.hover = rgb(0x303030).into();
            palette.key = rgb(0x303030).into();
            palette.field = rgb(0x262626).into();
            palette.focus_border = rgb(0x85858b).into();
        }
        palette
    }

    pub(crate) fn collection_input_theme(self) -> Theme {
        Theme {
            accent: self.focus_border,
            ..self.theme
        }
    }
    pub(crate) fn input_theme(self) -> Theme {
        Theme {
            muted_text: self.subtle,
            ..self.theme
        }
    }
}

macro_rules! icons {
    ($($name:ident => $path:literal),+ $(,)?) => {
        #[derive(Clone, Copy)]
        pub(crate) enum Icon { $($name),+ }

        impl Icon {
            fn path(self) -> &'static str {
                match self { $(Self::$name => $path),+ }
            }
        }

        pub(crate) struct Icons;

        impl AssetSource for Icons {
            fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
                let bytes: &[u8] = match path {
                    $($path => include_bytes!(concat!("../assets/icons/", $path, ".svg")),)+
                    // GPUI Kit components draw bundled Lucide icons such as
                    // `icons/search.svg` from their own embedded catalog.
                    _ => return gpui_kit::assets::Assets.load(path),
                };
                Ok(Some(Cow::Borrowed(bytes)))
            }

            fn list(&self, path: &str) -> gpui::Result<Vec<SharedString>> {
                let mut paths: Vec<SharedString> = [$($path),+].into_iter().filter(|name| name.starts_with(path)).map(Into::into).collect();
                paths.extend(gpui_kit::assets::Assets.list(path)?);
                Ok(paths)
            }
        }
    };
}

icons! {
    Search => "search",
    Back => "back",
    Right => "right",
    App => "app",
    Settings => "settings",
    Refresh => "refresh",
    Info => "info",
    Link => "link",
    Calculator => "calculator",
    Copy => "copy",
    Pin => "pin",
    Open => "open",
    Empty => "empty",
    Glass => "glass",
    Theme => "theme",
    Warning => "warning",
    Doc => "doc",
    Image => "image",
    Clipboard => "clipboard",
    Layers => "layers",
    ChevronDown => "chevron-down",
    ChevronUp => "chevron-up",
    Terminal => "terminal",
    Plus => "plus",
    Edit => "edit",
    Trash => "trash",
    Play => "play",
    Stop => "stop",
    ClipboardList => "clipboard-list",
    ClipboardImage => "clipboard-image",
    ClipboardFile => "clipboard-file",
    Documents => "documents",
    Code => "code",
    WindowLayout => "window-layout",
    WindowMinimize => "window-minimize",
    WindowRestore => "window-restore",
    WindowDisplay => "window-display",
    WindowDisplayPrevious => "window-display-previous",
    WindowMove => "window-move",
    WindowClose => "window-close",
    Windows => "windows",
    CheckList => "check-list",
}

pub(crate) fn window_layout_tile(
    region: ansa_platform_api::window::management::Region,
    size: f32,
    palette: Palette,
) -> Div {
    let [x, y, width, height] = region.normalized();
    let w = size * 0.62;
    let h = size * 0.46;
    let stroke = (size * 0.045).clamp(1., 2.5);
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .bg(palette.theme.surface)
        .child(
            div()
                .relative()
                .w(px(w))
                .h(px(h))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(2.))
                        .border(px(stroke))
                        .border_color(palette.accent_text),
                )
                .child(
                    div()
                        .absolute()
                        .left(px(stroke + (w - 2. * stroke) * x))
                        .top(px(stroke + (h - 2. * stroke) * y))
                        .w(px((w - 2. * stroke) * width))
                        .h(px((h - 2. * stroke) * height))
                        .bg(palette.accent_text.opacity(0.64)),
                ),
        )
}

pub(crate) fn icon(glyph: Icon, size: f32, color: Hsla) -> Div {
    div()
        .size(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(svg().path(glyph.path()).size_full().text_color(color))
}

/// The ANSA mark rendered as text in the bundled pixel display face.
///
/// Using the glyph keeps the identity consistent with the typography instead of
/// shipping a second copy of the same shape as an SVG.
pub(crate) fn logo_mark(size: f32, color: Hsla) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .font_family(LOGO)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(size))
        .line_height(px(size))
        .text_color(color)
        .child(LOGO_MARK)
}

pub(crate) fn tile(glyph: Icon, size: f32, palette: Palette) -> Div {
    // No background box: a rounded quad at this size and contrast renders its
    // corners as a dotted fringe at fractional scaling, and a box that faint reads
    // as dirt rather than as a tile. The glyph itself is the mark — same column,
    // same optical size as application artwork, nothing to clip.
    div()
        .flex()
        .flex_none()
        .size(px(size))
        .items_center()
        .justify_center()
        .child(icon(glyph, (size * 0.66).round(), palette.theme.text))
}

struct AppIcon;

impl Asset for AppIcon {
    type Source = (String, PathBuf);
    type Output = Option<PathBuf>;

    fn load(
        (source, cache_dir): Self::Source,
        cx: &mut App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        cx.background_executor().spawn(async move {
            #[cfg(windows)]
            {
                ansa_platform_api::extract_icon_to_ico(&source, &cache_dir)
                    .ok()
                    .map(|icon| PathBuf::from(icon.path))
            }
            #[cfg(not(windows))]
            {
                let _ = cache_dir;
                ansa_platform_api::resolve_application_icon(&source).ok()
            }
        })
    }
}

pub(crate) fn command_tile(
    glyph: Icon,
    icon_source: Option<&str>,
    cache_dir: &Path,
    size: f32,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    if let Some(path) = app_icon_path(icon_source, cache_dir, window, cx) {
        // Native artwork keeps its own colours, but it sits in the same neutral
        // tile as a command glyph so the icon column stays monotone and aligned.
        return div()
            .size(px(size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px((size * 0.26).round()))
            .bg(palette.theme.surface)
            .child(
                img(path)
                    .size(px((size * 0.66).round()))
                    .with_fallback(move || icon(glyph, 16., palette.theme.text).into_any_element()),
            );
    }
    tile(glyph, size, palette)
}

fn app_icon_path(
    source: Option<&str>,
    cache_dir: &Path,
    window: &mut Window,
    cx: &mut App,
) -> Option<PathBuf> {
    window
        .use_asset::<AppIcon>(&(source?.to_owned(), cache_dir.to_path_buf()), cx)
        .flatten()
}

pub(crate) fn inline_app_icon(
    source: Option<&str>,
    cache_dir: &Path,
    color: Hsla,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let artwork = app_icon_path(source, cache_dir, window, cx).map_or_else(
        || icon(Icon::App, 16., color),
        |path| {
            div().size(px(16.)).flex_none().child(
                img(path)
                    .size(px(16.))
                    .object_fit(gpui::ObjectFit::Contain)
                    .with_fallback(move || icon(Icon::App, 16., color).into_any_element()),
            )
        },
    );
    div()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(artwork)
}

pub(crate) fn keys(labels: &[&str], palette: Palette) -> Div {
    use gpui_kit::component::kbd::Kbd;

    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .flex_none()
        .children(labels.iter().map(|label| {
            Kbd::label((*label).to_string())
                .flex()
                .items_center()
                .justify_center()
                .h(px(20.))
                .min_w(px(20.))
                .px_1()
                .py(px(0.))
                .rounded(px(5.))
                .border_1()
                .border_color(palette.theme.border)
                .bg(palette.key)
                .font_family(MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(11.))
                .line_height(px(13.))
                .text_color(palette.theme.muted_text)
                .into_any_element()
        }))
}

/// Small metadata chip (keywords, counts, statuses) built from GPUI Kit's Tag.
pub(crate) fn chip(
    label: impl Into<SharedString>,
    palette: Palette,
) -> gpui_kit::component::tag::Tag {
    use gpui_kit::component::tag::Tag;

    Tag::secondary()
        .outline()
        .h(px(20.))
        .max_w(px(120.))
        .px(px(8.))
        .py(px(2.))
        .rounded(px(5.))
        .border_1()
        .border_color(palette.theme.border)
        .bg(palette.key)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(11.))
        .line_height(px(16.))
        .text_color(palette.subtle)
        .truncate()
        .child(label.into())
}

pub(crate) fn section(label: impl Into<SharedString>, palette: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .flex_none()
        .h(px(30.))
        .px(px(10.))
        .text_size(px(12.5))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(palette.subtle)
        .child(label.into())
}

/// Display title matches using UTF-8 byte ranges for GPUI's text runs.
pub(crate) fn highlight(title: String, query: &str, accent: Hsla) -> StyledText {
    let query: Vec<_> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if query.is_empty() {
        return StyledText::new(title);
    }
    let chars: Vec<_> = title
        .char_indices()
        .flat_map(|(start, ch)| {
            let end = start + ch.len_utf8();
            ch.to_lowercase().map(move |lower| (lower, start..end))
        })
        .collect();
    let matches = |positions: &[(_, Range<usize>)]| {
        positions
            .iter()
            .map(|(_, range)| range.clone())
            .collect::<Vec<_>>()
    };
    let mut ranges = if let Some(run) = chars
        .windows(query.len())
        .find(|run| run.iter().map(|(ch, _)| *ch).eq(query.iter().copied()))
    {
        matches(run)
    } else {
        let mut remaining = chars.iter();
        query
            .into_iter()
            .map(|wanted| {
                remaining
                    .find(|(ch, _)| *ch == wanted)
                    .map(|(_, range)| range.clone())
            })
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default()
    };
    ranges.dedup();
    StyledText::new(title).with_highlights(ranges.into_iter().map(|range| {
        (
            range,
            HighlightStyle {
                color: Some(accent),
                ..Default::default()
            },
        )
    }))
}

pub(crate) struct ScrollThumb(pub(crate) Hsla);

impl UniformListDecoration for ScrollThumb {
    fn compute(
        &self,
        _: Range<usize>,
        bounds: Bounds<Pixels>,
        offset: Point<Pixels>,
        row_height: Pixels,
        count: usize,
        _: &mut Window,
        _: &mut App,
    ) -> AnyElement {
        let viewport = bounds.size.height;
        let content = row_height * count as f32;
        if content <= viewport || viewport <= px(0.) {
            return div().into_any_element();
        }
        let thumb = (viewport * (viewport / content)).max(px(20.)).min(viewport);
        let progress = (-offset.y / (content - viewport)).clamp(0., 1.);
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .right(px(SCROLLBAR_INSET))
                    .top(-offset.y + (viewport - thumb) * progress)
                    .w(px(SCROLLBAR_WIDTH))
                    .h(thumb)
                    .rounded(px(SCROLLBAR_WIDTH / 2.))
                    .bg(self.0),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod glass_tests {
    use super::*;

    fn composited(overlay: Hsla, base: Hsla) -> f32 {
        overlay.l * overlay.a + base.l * (1. - overlay.a)
    }

    #[test]
    fn glass_hairlines_stay_readable_over_any_desktop() {
        for light in [false, true] {
            let glass = Palette::for_window(light, true);
            let opaque = Palette::new(light);
            // Glass hairlines are derived from the text colour, so they never
            // equal the opaque theme's fixed border.
            assert_ne!(glass.line, opaque.line);
            assert_ne!(glass.scrollbar, opaque.scrollbar);

            // Separators, borders and the scrollbar are painted on the panel, so
            // they must contrast with the panel tone itself rather than with the
            // desktop showing through it.
            let panel = glass.theme.surface;
            for (name, overlay) in [
                ("separator", glass.line),
                ("border", glass.theme.border),
                ("scrollbar", glass.scrollbar),
            ] {
                let delta = (composited(overlay, panel) - panel.l).abs();
                assert!(
                    delta > 0.08,
                    "{name} is only {delta:.3} from the panel in light={light}"
                );
            }
        }
    }
}
