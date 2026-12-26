//! Colored Keyline icon tiles for search results and command settings.
//!
//! Tiles use a Tailwind CSS 400-to-500 gradient in both the light and dark
//! themes. Icons inside a tile use the matching filled Keyline glyph so the
//! silhouette stays legible on the colored background.

use rune::{Color, El, el};

use crate::icons::Icon;
use crate::theme::{Theme, rgb};
use crate::views::centered_glyph;

/// Tailwind CSS hues assigned to command icon tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Red,
    Orange,
    Amber,
    Yellow,
    Lime,
    Green,
    Emerald,
    Teal,
    Cyan,
    Sky,
    Blue,
    Indigo,
    Violet,
    Purple,
    Fuchsia,
    Pink,
    Rose,
    Slate,
}

impl Tone {
    /// Tailwind 400 shade used for the top of tile gradients.
    pub(crate) const fn shade_400(self) -> u32 {
        match self {
            Self::Red => 0xff6467,
            Self::Orange => 0xff8904,
            Self::Amber => 0xffb900,
            Self::Yellow => 0xfdc700,
            Self::Lime => 0x9ae600,
            Self::Green => 0x05df72,
            Self::Emerald => 0x00d492,
            Self::Teal => 0x00d5be,
            Self::Cyan => 0x00d3f2,
            Self::Sky => 0x00bcff,
            Self::Blue => 0x51a2ff,
            Self::Indigo => 0x7c86ff,
            Self::Violet => 0xa684ff,
            Self::Purple => 0xc27aff,
            Self::Fuchsia => 0xed6aff,
            Self::Pink => 0xfb64b6,
            Self::Rose => 0xff637e,
            Self::Slate => 0x90a1b9,
        }
    }

    /// Tailwind 500 shade used for the bottom of tile gradients.
    pub(crate) const fn shade_500(self) -> u32 {
        match self {
            Self::Red => 0xfb2c36,
            Self::Orange => 0xff6900,
            Self::Amber => 0xfe9a00,
            Self::Yellow => 0xf0b100,
            Self::Lime => 0x7ccf00,
            Self::Green => 0x00c950,
            Self::Emerald => 0x00bc7d,
            Self::Teal => 0x00bba7,
            Self::Cyan => 0x00b8db,
            Self::Sky => 0x00a6f4,
            Self::Blue => 0x2b7fff,
            Self::Indigo => 0x615fff,
            Self::Violet => 0x8e51ff,
            Self::Purple => 0xad46ff,
            Self::Fuchsia => 0xe12afb,
            Self::Pink => 0xf6339a,
            Self::Rose => 0xff2056,
            Self::Slate => 0x62748e,
        }
    }

    /// Top (400) and bottom (500) gradient colours for the tile.
    pub(crate) fn gradient(self) -> (Color, Color) {
        (rgb(self.shade_400()), rgb(self.shade_500()))
    }

    /// Dark glyph ink stays legible across the full 400-to-500 gradient.
    pub(crate) fn ink(self) -> Color {
        rgb(0x171717)
    }
}

/// The Tailwind hue for a command glyph.
pub(crate) const fn tone_for(glyph: Icon) -> Tone {
    use Icon::*;
    match glyph {
        Search
        | Info
        | Open
        | Clipboard
        | Windows
        | WindowMinimize
        | WindowMaximize
        | WindowRestore
        | WindowDisplay
        | WindowDisplayPrevious
        | WindowMove => Tone::Sky,
        Back | Right | ChevronDown | ChevronUp | Copy | Empty | Glass => Tone::Slate,
        App => Tone::Indigo,
        Settings => Tone::Orange,
        Refresh | Play | CheckList | Check => Tone::Green,
        Link | ClipboardImage => Tone::Cyan,
        Calculator | Warning | Layers | Puzzle | Folder => Tone::Amber,
        Pin => Tone::Rose,
        Doc => Tone::Purple,
        Image => Tone::Pink,
        Terminal => Tone::Emerald,
        Plus => Tone::Lime,
        Edit => Tone::Yellow,
        Trash | Stop | Close | Aperture | Camera | SwitchCamera => Tone::Red,
        ClipboardList | WindowLayout => Tone::Blue,
        ClipboardFile => Tone::Indigo,
        Documents | Theme => Tone::Violet,
        Code | Mirror => Tone::Teal,
        Sparkles => Tone::Fuchsia,
        Confetti => Tone::Pink,
    }
}

/// A rounded command icon tile: Tailwind 400-to-500 vertical gradient with the
/// filled Keyline glyph in a contrasting ink colour.
pub(crate) fn glyph_tile(glyph: Icon, size: f32, t: Theme, selected: bool, scale: f32) -> El {
    let tone = tone_for(glyph);
    let (top, bottom) = tone.gradient();
    let border = match (t.dark, selected) {
        (true, true) => Color::WHITE.alpha(0.34),
        (true, false) => Color::WHITE.alpha(0.12),
        (false, true) => Color::BLACK.alpha(0.24),
        (false, false) => Color::BLACK.alpha(0.08),
    };
    el().size(size, size)
        .center()
        .radius((size * 0.28).clamp(6.0, 11.0))
        .continuous_corners()
        .fill(bottom)
        .gradient(top, bottom)
        .border(1.0, border)
        .child(centered_glyph(
            glyph.two_tone_rune().unwrap_or_else(|| glyph.filled_rune()),
            size,
            size * 0.58,
            tone.ink(),
            scale,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_use_tailwind_400_to_500_gradient_for_both_themes() {
        assert_eq!(tone_for(Icon::Aperture), Tone::Red);
        assert_eq!(Tone::Red.gradient(), (rgb(0xff6467), rgb(0xfb2c36)));
        assert_eq!(Tone::Sky.gradient(), (rgb(0x00bcff), rgb(0x00a6f4)));
        assert_eq!(Tone::Yellow.gradient(), (rgb(0xfdc700), rgb(0xf0b100)));
        assert_eq!(Tone::Indigo.ink(), rgb(0x171717));
        assert_eq!(Tone::Yellow.ink(), rgb(0x171717));
        assert!(Icon::Aperture.two_tone_rune().is_some());
        assert!(Icon::Settings.two_tone_rune().is_none());
    }
}
