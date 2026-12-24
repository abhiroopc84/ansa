# Brand assets

The mark is the `{}` glyphs of **Micro 5**, the pixel typeface already bundled for
the launcher (`crates/ui-rune/assets/fonts/Micro5-Regular.ttf`, SIL Open Font
License 1.1), set with no gap between the two characters. It is the same drawing
the app paints in its search bar (`views::launcher::logo_style` cancels the
font's one-unit trailing side bearing with negative tracking), so the icon and
the in-window mark are the same drawing rather than two interpretations.

## Geometry

Micro 5 is a pixel face, so the joined glyphs are an exact **6 × 6 grid of unit
blocks**:

```
.####.
.#..#.
#....#
#....#
.#..#.
.####.
```

Each brace is 3 units wide and 6 units tall; the font advances a glyph by 4 units
(one unit of trailing space), and the mark closes that gap. Sixteen of the 36
grid cells are inked, the mark is symmetric on both axes, and every raster size
is the same artwork.

| File | Use |
|---|---|
| `ansa-icon.svg` | Vector master of the application tile (dark tile, light mark, 22.37 % corner radius) |
| `ansa-mark.svg` | Transparent mark only, `currentColor`, 1:1 — for headers and inline art |
| `ansa-mark-dark.png` / `ansa-mark-light.png` | Light mark for dark surfaces / dark mark for light surfaces |
| `ansa-1024.png` … `ansa-32.png` | Raster ladder of the dark application tile |
| `ansa-light-256.png` … `ansa-light-32.png` | Raster ladder of the light application tile |
| `ansa-dev-*.png` / `ansa-dev.ico` | Development-build icon (blue blueprint tile) |
| `ansa-alpha-*.png` / `ansa-alpha.ico` | Alpha-channel icon (orange blueprint tile) |
| `ansa.ico` | Windows stable icon, 7 sizes (256 → 16) — embedded by `apps/desktop/build.rs` and used by the installer |
| `ansa-light.ico` | Light-appearance stable icon, resource id 2 |
| `ansa-icon-dark-rounded.png` / `ansa-icon-light-rounded.png` | Rounded tile renders for docs and brand surfaces |
| `ansa-social.svg` / `ansa-social-1280x640.png` | Social preview / Open Graph card |

The app picks its Windows icon resource by build: debug builds use the dev tile
(blue blueprint), prerelease builds (version with a suffix such as `-alpha.1`)
use the alpha tile (orange blueprint), and stable builds use the light or dark
tile to match the appearance.

## Regenerating

```sh
python scripts/brand/render-icons.py          # ladders, ICOs, marks, SVGs
python scripts/brand/render-icons.py --check  # geometry sanity only
python scripts/brand/render-icons.py --source path/to/exported-icons
```

The script needs Pillow (development only; the product has no Python dependency).
It reads `dark-icon.png`, `light-icon.png`, `dev-icon.png` and `alpha-icon.png`
from the sibling design checkout (`../design/assets` by default). The checked-in
SVGs are rewritten from the same mark table, so the grid and the raster assets
cannot drift apart.

The social card is rendered from `ansa-social.svg` at 1280×640 with a headless
browser; the checked-in PNG is the output. Keep the SVG as the source.

## Rules

- Do not recolour the mark, rotate it, add a glow, a shadow or an outline.
- Do not place it on a busy photographic background. Dark neutral surfaces are the
  default treatment; the light variants exist for light surfaces.
- Do not set the wordmark in any font other than Micro 5 if you are drawing it.
- Do not open a gap between the two braces; the mark is set touching.
- Do not upscale a small raster; use the SVG.

## Licensing

The mark is set in Micro 5, which is licensed under the SIL Open Font License 1.1
(see `crates/ui-rune/assets/fonts/OFL.txt`). The OFL permits embedding and
rendering, including in logos; the reserved font name applies to modified *font*
files, not to artwork drawn with the font. Attribution lives in
[`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md) and
[`crates/ui-rune/assets/fonts/README.md`](../../crates/ui-rune/assets/fonts/README.md).
