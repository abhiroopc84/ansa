# Extension logo artwork

Supplied artwork for the four official extensions, copied unchanged into this folder:

- `spotify.svg` — supplied `Spotify_icon.svg` (green disc with transparent wave cut-outs).
- `homebrew.svg` — supplied `Homebrew_logo.svg` (full-colour amber mug, foam and black outline).
- `color-picker.svg` — supplied `Color_circle_(RGB).svg` (RGB colour circle with radial highlight).
- `github-black.svg` / `github-white.svg` — supplied `GitHub_Invertocat_Black.svg` and `GitHub_Invertocat_White.svg`. The black mark is drawn on light UI and the white mark on dark UI.

Each SVG is rasterized once at 256 px, then downsampled with Rune's linear-light premultiplied-alpha area filter to the physical pixel size it will be drawn at and cached per size. This avoids aliasing from sampling a high-resolution texture directly into a small row slot while preserving the supplied artwork and colours. The marks remain the property of their respective owners and identify only the corresponding extensions.
