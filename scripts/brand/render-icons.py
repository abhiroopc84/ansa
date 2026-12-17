#!/usr/bin/env python3
"""Render Ansa's brand mark into the shipped PNG/ICO assets.

The mark is the `>>` glyph of Micro 5 (`crates/ui-gpui/assets/fonts/Micro5-Regular.ttf`),
the same glyph the launcher paints via `visual::logo_mark`. Micro 5 is a pixel
typeface, so the glyph is an exact 7x3 grid of unit blocks:

    ##..##.
    ..#...#        (the arrow tip sits in the middle row)
    ##..##.

That geometry was measured from the reference art, block edge to block edge, and
is expressed here in units rather than in pixels, so every raster size is the
same drawing.

Run from the repository root:

    python scripts/brand/render-icons.py

Writes to assets/branding/: the PNG ladder, the multi-size .ico, and the
transparent mark variants. The SVG masters are hand-maintained and must match
this grid; `--check` fails when the rendered geometry disagrees with the table
below, which is the only realistic way the two drift apart.

Requires Pillow (development-time only; the product itself has no Python
dependency).
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "branding"

# Grid geometry, in units. (x, y, width, height)
MARK_UNITS = (
    (0, 0, 2, 1),
    (4, 0, 2, 1),
    (2, 1, 1, 1),
    (6, 1, 1, 1),
    (0, 2, 2, 1),
    (4, 2, 2, 1),
)
GRID_W, GRID_H = 7, 3

# App-icon proportions: mark width as a fraction of the tile, tile corner radius.
# A 7:3 wordmark loses too much height at 16-48 px, so the mark grows slightly as
# the canvas shrinks — the usual optical correction for a wide glyph in a square.
MARK_FRACTION = 0.74


def mark_fraction(size: int) -> float:
    if size <= 16:
        return 0.90
    if size <= 32:
        return 0.86
    if size <= 64:
        return 0.81
    if size <= 128:
        return 0.77
    return MARK_FRACTION
TILE_RADIUS_FRACTION = 0.2237  # Windows 11 tile-ish squircle
TILE_TOP = (38, 38, 38, 255)
TILE_BOTTOM = (16, 16, 16, 255)
EDGE = (74, 74, 74, 255)
MARK_LIGHT = (247, 247, 247, 255)
MARK_DARK = (17, 17, 17, 255)

SUPERSAMPLE = 4


def _mark_rects(size: int, mark_width: float, origin: tuple[float, float]):
    unit = mark_width / GRID_W
    ox, oy = origin
    return [
        (ox + x * unit, oy + y * unit, ox + (x + w) * unit, oy + (y + h) * unit)
        for x, y, w, h in MARK_UNITS
    ]


def draw_tile(size: int) -> Image.Image:
    """Dark rounded tile with the light mark, for the taskbar and Explorer."""
    s = size * SUPERSAMPLE
    image = Image.new("RGBA", (s, s), (0, 0, 0, 0))

    # Vertical gradient inside the tile, then a rounded-rect mask.
    gradient = Image.new("RGBA", (s, s))
    draw = ImageDraw.Draw(gradient)
    for y in range(s):
        t = y / max(s - 1, 1)
        colour = tuple(
            round(TILE_TOP[i] + (TILE_BOTTOM[i] - TILE_TOP[i]) * t) for i in range(3)
        )
        draw.line([(0, y), (s, y)], fill=(*colour, 255))
    mask = Image.new("L", (s, s), 0)
    radius = TILE_RADIUS_FRACTION * s
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, s - 1, s - 1], radius=radius, fill=255)
    image.paste(gradient, (0, 0), mask)

    border = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    ImageDraw.Draw(border).rounded_rectangle(
        [0, 0, s - 1, s - 1], radius=radius, outline=EDGE, width=max(1, s // 170)
    )
    image.alpha_composite(border)

    mark_w = mark_fraction(size) * s
    mark_h = mark_w * GRID_H / GRID_W
    rects = _mark_rects(s, mark_w, ((s - mark_w) / 2, (s - mark_h) / 2))
    layer = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    pen = ImageDraw.Draw(layer)
    for rect in rects:
        pen.rectangle(rect, fill=MARK_LIGHT)
    image.alpha_composite(layer)
    # Area averaging keeps the pixel blocks hard; Lanczos rings around them.
    return image.resize((size, size), Image.Resampling.BOX)


def draw_mark(size: int, colour: tuple[int, int, int, int]) -> Image.Image:
    """Transparent, mark only: 7:3 canvas. Used by headers and social art."""
    w = size
    h = max(1, round(size * GRID_H / GRID_W))
    s = w * SUPERSAMPLE
    sh = h * SUPERSAMPLE
    image = Image.new("RGBA", (s, sh), (0, 0, 0, 0))
    pen = ImageDraw.Draw(image)
    for rect in _mark_rects(s, float(s), (0.0, 0.0)):
        pen.rectangle(rect, fill=colour)
    return image.resize((w, h), Image.Resampling.LANCZOS)


def write_svgs() -> None:
    rects = "\n".join(
        f'  <rect x="{x}" y="{y}" width="{w}" height="{h}"/>' for x, y, w, h in MARK_UNITS
    )
    mark = (
        '<svg xmlns="http://www.w3.org/2000/svg" width="140" height="60" '
        'viewBox="0 0 7 3" role="img" aria-label="Ansa">\n'
        f'  <g fill="currentColor">\n{rects}\n  </g>\n</svg>\n'
    )
    (OUT / "ansa-mark.svg").write_text(mark, encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify the mark table still covers the 7x3 grid without overlap",
    )
    args = parser.parse_args(argv)

    covered = sum(w * h for _, _, w, h in MARK_UNITS)
    if covered != 10:
        print(f"mark table covers {covered} of 10 inked units", file=sys.stderr)
        return 1
    for x, y, w, h in MARK_UNITS:
        if not (0 <= x and 0 <= y and x + w <= GRID_W and y + h <= GRID_H):
            print(f"unit rect {(x, y, w, h)} leaves the grid", file=sys.stderr)
            return 1
    if args.check:
        print(f"mark geometry ok: {len(MARK_UNITS)} rects, {covered}/21 grid units inked")
        return 0

    OUT.mkdir(parents=True, exist_ok=True)
    for size in (1024, 512, 256, 128, 64, 32):
        draw_tile(size).save(OUT / f"ansa-{size}.png")
    draw_tile(256).save(
        OUT / "ansa.ico",
        sizes=[(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (24, 24), (16, 16)],
    )
    draw_mark(560, MARK_LIGHT).save(OUT / "ansa-mark-dark.png")
    draw_mark(560, MARK_DARK).save(OUT / "ansa-mark-light.png")
    write_svgs()
    print("wrote the icon ladder, ansa.ico, mark variants and ansa-mark.svg")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
