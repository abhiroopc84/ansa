//! Semantic colour tokens and Liquid Glass surface styling for ansa.

use rune::{BackdropBlur, Color, El, Shadow, el};

/// Horizontal launcher width (logical points), matching the reference panel.
pub(crate) const WIDTH: f32 = 860.0;
/// Search / breadcrumb header height.
pub(crate) const HEADER_HEIGHT: f32 = 54.0;
/// Results + preview region height.
pub(crate) const CONTENT_HEIGHT: f32 = 440.0;
/// Inset of the floating footer buttons from the launcher border.
pub(crate) const FLOATING_FOOTER_INSET: f32 = 10.0;
/// Height of the bottom fade where content dissolves under the floating buttons.
pub(crate) const FLOATING_FOOTER_FADE: f32 = 56.0;
/// Bottom clearance for content inside surfaces that render the floating footer
/// pills: footer inset (10) + pill height (36) + gap (12), matching the launcher
/// list padding and keeping content above both the pills and the bottom fade.
pub(crate) const FLOATING_FOOTER_CLEARANCE: f32 = FLOATING_FOOTER_INSET + 48.0;
/// Form header + body + footer height.
pub(crate) const FORM_HEIGHT: f32 = 582.0;
/// Form footer height.
pub(crate) const FORM_FOOTER_HEIGHT: f32 = 48.0;
/// Open Camera preview height above the floating footer pills (normalized from
/// the reference recording: 550×348 window at 860pt width).
pub(crate) const CAMERA_PREVIEW_HEIGHT: f32 = 499.0;
/// Height allowance retained from the reference camera window's footer strip;
/// the preview now runs behind the floating pills to the bottom edge.
pub(crate) const CAMERA_FOOTER_HEIGHT: f32 = 45.0;
/// Total Open Camera surface height (outer size unchanged).
pub(crate) const CAMERA_HEIGHT: f32 = CAMERA_PREVIEW_HEIGHT + CAMERA_FOOTER_HEIGHT;
/// Launcher silhouette radius. One clean curve shared by the panel and the
/// window shadow; inner surfaces step down from it so corners stay related.
pub(crate) const CORNER_RADIUS: f32 = 20.0;
/// Compact radius used by the demo capture mode (shadow disabled).
pub(crate) const CAPTURE_CORNER_RADIUS: f32 = 12.0;
/// Transparent margin inside the native window so Rune's outer shadow is not
/// clipped at the window edge.
pub(crate) const SHELL_MARGIN: f32 = 16.0;
/// Inner corner hierarchy: modal/overlay panels, cards, rows, controls, keycaps,
/// and icon tiles. Keeping these in one place avoids the mixed radii that made
/// the first Rune port look noisy.
pub(crate) const MODAL_RADIUS: f32 = 16.0;
pub(crate) const CARD_RADIUS: f32 = 14.0;
pub(crate) const ROW_RADIUS: f32 = 10.0;
pub(crate) const CONTROL_RADIUS: f32 = 9.0;
pub(crate) const CHIP_RADIUS: f32 = 8.0;
pub(crate) const KEYCAP_RADIUS: f32 = 6.0;
/// Result row heights.
pub(crate) const ROW_HEIGHT: f32 = 48.0;

pub(crate) fn rgb(hex: u32) -> Color {
    Color::srgb(hex)
}

pub(crate) const CLEAR: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 0.0,
};

/// The Oxocarbon IBM Carbon palette with Liquid Glass derived tokens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Theme {
    /// Window/page background.
    pub background: Color,
    /// Raised panels, menus and result rows.
    pub surface: Color,
    /// Stronger raised surface for hover and selected rows.
    pub surface_raised: Color,
    /// Primary text.
    pub text: Color,
    /// Secondary labels, hints and placeholders.
    pub muted_text: Color,
    /// Tertiary labels, hints and placeholders.
    pub faint: Color,
    /// Monotone accent used for focus, the caret and active affordances.
    pub accent: Color,
    /// Stronger accent for filled affordances.
    pub accent_strong: Color,
    /// Text painted on top of accent fills.
    pub on_accent: Color,
    /// Translucent accent wash behind selections and keywords.
    pub selection: Color,
    /// Hairline borders and separators.
    pub border: Color,
    /// Stronger border for inputs, keycaps and focus affordances.
    pub border_strong: Color,
    /// Destructive actions and error states.
    pub danger: Color,
    /// Hover wash for inactive controls.
    pub hover: Color,
    /// Input field background.
    pub field: Color,
    /// Neutral icon tile background.
    pub tile: Color,
    /// Glass tint painted over the platform material.
    pub glass_tint: Color,
    /// Specular highlight along the glass rim.
    pub glass_rim: Color,
    /// Whether translucent glass surfaces are active.
    pub glass: bool,
    /// Whether the palette is dark.
    pub dark: bool,
}

impl Theme {
    pub(crate) fn new(light: bool, glass: bool) -> Self {
        if light {
            Self {
                background: rgb(0xffffff),
                surface: if glass {
                    rgb(0xf1f1f1).alpha(0.42)
                } else {
                    rgb(0xf1f1f1)
                },
                surface_raised: if glass {
                    rgb(0xe4e4e4).alpha(0.55)
                } else {
                    rgb(0xe4e4e4)
                },
                text: rgb(0x171717),
                muted_text: if glass { rgb(0x3f3f3f) } else { rgb(0x4b4b4b) },
                faint: rgb(0x717171),
                accent: rgb(0x171717),
                accent_strong: rgb(0x2c2c2c),
                on_accent: rgb(0xffffff),
                selection: Color::BLACK.alpha(0.10),
                border: if glass {
                    Color::BLACK.alpha(0.10)
                } else {
                    rgb(0xe1e1e1)
                },
                border_strong: if glass {
                    Color::BLACK.alpha(0.18)
                } else {
                    rgb(0xc6c6c6)
                },
                danger: rgb(0xd92d2d),
                hover: if glass {
                    Color::BLACK.alpha(0.055)
                } else {
                    rgb(0xededed)
                },
                field: if glass {
                    Color::WHITE.alpha(0.55)
                } else {
                    rgb(0xf3f3f3)
                },
                tile: if glass {
                    Color::BLACK.alpha(0.045)
                } else {
                    rgb(0xf2f2f2)
                },
                glass_tint: rgb(0xf8f8f8).alpha(0.24),
                glass_rim: Color::WHITE.alpha(0.65),
                glass,
                dark: false,
            }
        } else {
            Self {
                background: rgb(0x121212),
                surface: if glass {
                    Color::WHITE.alpha(0.055)
                } else {
                    rgb(0x1c1c1c)
                },
                surface_raised: if glass {
                    Color::WHITE.alpha(0.11)
                } else {
                    rgb(0x2b2b2b)
                },
                text: rgb(0xf5f5f5),
                muted_text: if glass { rgb(0xc9c9c9) } else { rgb(0xbdbdbd) },
                faint: if glass { rgb(0x9c9c9c) } else { rgb(0x8c8c8c) },
                accent: rgb(0xf5f5f5),
                accent_strong: rgb(0xe2e2e2),
                on_accent: rgb(0x161616),
                selection: Color::WHITE.alpha(0.14),
                border: if glass {
                    Color::WHITE.alpha(0.13)
                } else {
                    rgb(0x343434)
                },
                border_strong: if glass {
                    Color::WHITE.alpha(0.24)
                } else {
                    rgb(0x4b4b4b)
                },
                danger: rgb(0xff6b6b),
                hover: if glass {
                    Color::WHITE.alpha(0.08)
                } else {
                    rgb(0x303030)
                },
                field: if glass {
                    Color::WHITE.alpha(0.07)
                } else {
                    rgb(0x222222)
                },
                tile: if glass {
                    Color::WHITE.alpha(0.07)
                } else {
                    rgb(0x242424)
                },
                glass_tint: rgb(0x121212).alpha(0.50),
                glass_rim: Color::WHITE.alpha(0.34),
                glass,
                dark: true,
            }
        }
    }

    /// In-window backdrop blur radius when glass is active; `0.0` disables it.
    pub(crate) fn glass_blur(self, sigma: f32) -> f32 {
        if self.glass { sigma } else { 0.0 }
    }

    /// Floating footer button fill: a slightly denser glass tint than inner cards.
    pub(crate) fn floating_fill(self, raised: bool) -> Color {
        if self.glass {
            match (self.dark, raised) {
                (true, true) => rgb(0x282828).alpha(0.62),
                (true, false) => rgb(0x1a1a1a).alpha(0.50),
                (false, true) => Color::WHITE.alpha(0.60),
                (false, false) => Color::WHITE.alpha(0.42),
            }
        } else if raised {
            self.surface_raised
        } else {
            self.surface
        }
    }

    /// Filled primary button glass; slightly translucent so the backdrop reads through.
    pub(crate) fn accent_fill(self) -> Color {
        if self.glass {
            self.accent.alpha(if self.dark { 0.86 } else { 0.84 })
        } else {
            self.accent
        }
    }

    /// In-window glass must sample our own content (including camera frames),
    /// so it is composited above the content instead of using a native underlay.
    pub(crate) fn popup(self, surface: El, blur: f32) -> El {
        if self.glass {
            let (top, bottom) = if self.dark {
                (rgb(0x303030).alpha(0.87), rgb(0x171717).alpha(0.84))
            } else {
                (Color::WHITE.alpha(0.92), rgb(0xf0f0f0).alpha(0.83))
            };
            self.glass_finish(surface, blur).gradient(top, bottom)
        } else {
            surface.fill(self.surface).border(1.0, self.border_strong)
        }
    }

    /// Apply the same top-lit rim and vibrancy to floating glass controls.
    pub(crate) fn glass_finish(self, surface: El, blur: f32) -> El {
        surface
            .continuous_corners()
            .backdrop_blur(BackdropBlur::new(blur).saturate(1.08))
            .border_gradient(
                1.0,
                Color::WHITE.alpha(if self.dark { 0.31 } else { 0.85 }),
                if self.dark {
                    Color::WHITE.alpha(0.15)
                } else {
                    Color::BLACK.alpha(0.17)
                },
            )
    }

    /// Small controls take the same directional light without another backdrop pass.
    pub(crate) fn control(self, surface: El, fill: Color, border: Color) -> El {
        let surface = surface.fill(fill);
        if self.glass {
            surface
                .gradient(
                    Color::WHITE.alpha(if self.dark { 0.08 } else { 0.31 }),
                    Color::WHITE.alpha(0.0),
                )
                .border_gradient(
                    1.0,
                    Color::WHITE.alpha(if self.dark { 0.23 } else { 0.76 }),
                    border,
                )
        } else {
            surface.border(1.0, border)
        }
    }

    /// The window's glass edge and reflection sit above the native material
    /// and below the content, including when a compositor cannot blur.
    pub(crate) fn window_sheen(self, surface: El) -> El {
        let strength = if self.dark { 0.23 } else { 0.54 };
        surface
            .border_gradient(
                1.0,
                self.glass_rim,
                if self.dark {
                    Color::WHITE.alpha(0.10)
                } else {
                    Color::BLACK.alpha(0.16)
                },
            )
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .radial_gradient(
                        [0.13, 0.0],
                        465.0,
                        [
                            (0.0, Color::WHITE.alpha(strength)),
                            (0.48, Color::WHITE.alpha(strength * 0.39)),
                            (1.0, Color::WHITE.alpha(0.0)),
                        ],
                    ),
            )
    }

    /// Use AppKit's live material with a small tint above it to keep the
    /// foreground readable over bright or highly saturated backdrops.
    pub(crate) fn macos_window_glass(self, surface: El) -> El {
        use rune::SystemMaterial;

        let tint = if self.dark {
            rgb(0x10131a)
        } else {
            Color::WHITE
        };
        let opacity = if self.dark { 0.16 } else { 0.14 };
        surface
            .fill(tint.alpha(0.78))
            .system_material(SystemMaterial::Glass)
            .child(
                el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .fill(tint.alpha(opacity)),
            )
    }

    /// Panel fill: translucent tint over the live platform material when glass is on.
    pub(crate) fn panel_fill(self, glass: bool) -> Color {
        if glass {
            self.glass_tint
        } else {
            self.background
        }
    }

    /// Translucent selection wash used for the focused row.
    pub(crate) fn selected(self, glass: bool) -> Color {
        if glass {
            if self.dark {
                Color::WHITE.alpha(0.13)
            } else {
                Color::BLACK.alpha(0.075)
            }
        } else {
            self.surface_raised
        }
    }

    /// Layered elevation shadows: contact + ambient, like a floating glass panel.
    pub(crate) fn panel_shadows(self) -> [Shadow; 2] {
        let ambient_alpha = if self.dark { 0.40 } else { 0.18 };
        let contact_alpha = if self.dark { 0.34 } else { 0.12 };
        [
            Shadow {
                x: 0.0,
                y: 2.0,
                blur: 6.0,
                spread: 0.0,
                color: Color::BLACK.alpha(contact_alpha),
                inset: false,
            },
            Shadow {
                x: 0.0,
                y: 16.0,
                blur: 44.0,
                spread: -6.0,
                color: Color::BLACK.alpha(ambient_alpha),
                inset: false,
            },
        ]
    }
}
