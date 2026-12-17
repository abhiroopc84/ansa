# Brand assets

The mark is the `>>` glyph of **Micro 5**, the pixel typeface already bundled for
the launcher's wordmark (`crates/ui-gpui/assets/fonts/Micro5-Regular.ttf`, SIL Open
Font License 1.1). It is what the app paints via `visual::logo_mark`, so the icon
and the in-window wordmark are the same drawing rather than two interpretations.

## Geometry

Micro 5 is a pixel face, so the glyph is an exact **7 × 3 grid of unit blocks**:

```
##..##.
..#...#
##..##.
```

Measured edge to edge from the reference art: two-unit bars, one-unit arrow tips,
one-unit gaps, three units tall, 10 of the 21 grid cells inked. Every raster size
is that same grid, so nothing is redrawn per size.

| File | Use |
|---|---|
| `ansa-icon.svg` | Vector master of the application tile (dark tile, light mark, 22.37 % corner radius) |
| `ansa-mark.svg` | Transparent mark only, `currentColor`, 7:3 — for headers and inline art |
| `ansa-mark-dark.png` / `ansa-mark-light.png` | Light mark for dark surfaces / dark mark for light surfaces |
| `ansa-1024.png` … `ansa-32.png` | Raster ladder of the tile |
| `ansa.ico` | Windows icon, 7 sizes (256 → 16) — embedded by `apps/desktop/build.rs` and used by the installer |
| `ansa-social.svg` / `ansa-social-1280x640.png` | Social preview / Open Graph card |

The mark grows from 74 % of the tile width at 256 px and above to 90 % at 16 px:
a 7:3 wordmark loses all its height in a square at small sizes, so the small sizes
are optically corrected. That is the only difference between sizes.

## Regenerating

```sh
python scripts/brand/render-icons.py          # PNGs, ICO, mark variants, ansa-mark.svg
python scripts/brand/render-icons.py --check  # geometry sanity only
```

The script needs Pillow (development only; the product has no Python dependency).
The two SVGs are hand-maintained and must match the same grid — if you change one,
change both, then re-render so the ICO and the ladder follow.

The social card is rendered from `ansa-social.svg` at 1280×640 with a headless
browser; the checked-in PNG is the output. Keep the SVG as the source.

## Rules

- Do not recolour the mark, rotate it, add a glow, a shadow or an outline.
- Do not place it on a busy photographic background. Dark neutral surfaces are the
  default treatment; the light variants exist for light surfaces.
- Do not set the wordmark in any font other than Micro 5 if you are drawing it.
- Do not upscale a small raster; use the SVG.

## Licensing

The mark is set in Micro 5, which is licensed under the SIL Open Font License 1.1
(see `crates/ui-gpui/assets/fonts/OFL.txt`). The OFL permits embedding and
rendering, including in logos; the reserved font name applies to modified *font*
files, not to artwork drawn with the font. Attribution lives in
[`THIRD_PARTY_NOTICES.md`](../../THIRD_PARTY_NOTICES.md) and
[`crates/ui-gpui/assets/fonts/README.md`](../../crates/ui-gpui/assets/fonts/README.md).
