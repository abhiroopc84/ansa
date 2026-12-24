#!/usr/bin/env python3
"""Build Ansa's shipped brand assets from the exported icon artwork.

The mark is the `{}` braces of Micro 5 set with no gap between the glyphs: the
two 3x6 glyphs meet edge to edge and form an exact 6x6 grid of unit blocks:

    .####.
    .#..#.
    #....#
    #....#
    .#..#.
    .####.

The launcher paints the same drawing in its search bar (Micro 5 with one grid
unit of negative tracking closes the font's trailing side bearing). The four
exported app icons carry the coloured tiles around that mark:

    dark-icon.png   dark tile, light mark       (stable, dark appearance)
    light-icon.png  light tile, dark mark       (stable, light appearance)
    dev-icon.png    blue blueprint tile         (development builds)
    alpha-icon.png  orange blueprint tile       (alpha builds)

Run from the repository root:

    python scripts/brand/render-icons.py
    python scripts/brand/render-icons.py --source C:/Users/abhir/design/assets
    python scripts/brand/render-icons.py --check

Requires Pillow (development-time only; the product itself has no Python
dependency). `--source` defaults to the sibling design checkout
`../design/assets`.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets" / "branding"
DEFAULT_SOURCE = ROOT.parent / "design" / "assets"

# Grid geometry of the "{}" mark, in units. (x, y, width, height)
MARK_UNITS = (
    (1, 0, 4, 1),
    (1, 1, 1, 1),
    (4, 1, 1, 1),
    (0, 2, 1, 2),
    (5, 2, 1, 2),
    (1, 4, 1, 1),
    (4, 4, 1, 1),
    (1, 5, 4, 1),
)
GRID_W, GRID_H = 6, 6
MARK_CELLS = 16

# Tile artwork. The exported sources are 3000x3000 RGBA PNGs with the rounded
# tile silhouette already baked in; resizing is the only per-size difference.
SOURCES = {
    "dark": "dark-icon.png",
    "light": "light-icon.png",
    "dev": "dev-icon.png",
    "alpha": "alpha-icon.png",
}

ICO_SIZES = [(256, 256), (128, 128), (64, 64), (48, 48), (32, 32), (24, 24), (16, 16)]
DARK_LADDER = (1024, 512, 256, 128, 64, 32)
THEMED_LADDER = (256, 128, 64, 32)
ROUNDED_ICON_SIZE = 512
MARK_SIZE = 560

MARK_LIGHT = (247, 247, 247, 255)
MARK_DARK = (17, 17, 17, 255)


def load_source(source: Path, key: str) -> Image.Image:
    path = source / SOURCES[key]
    if not path.is_file():
        raise FileNotFoundError(f"missing source artwork {path}")
    return Image.open(path).convert("RGBA")


def resized(image: Image.Image, size: int) -> Image.Image:
    return image.resize((size, size), Image.Resampling.LANCZOS)


def write_ico(image: Image.Image, path: Path) -> None:
    base = resized(image, 256)
    base.save(path, format="ICO", sizes=ICO_SIZES)


def draw_mark(size: int, colour: tuple[int, int, int, int]) -> Image.Image:
    """Transparent mark only: 1:1 canvas, exact 6x6 unit grid."""
    unit = size / GRID_W
    image = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    pen = ImageDraw.Draw(image)
    for x, y, w, h in MARK_UNITS:
        pen.rectangle(
            (
                round(x * unit),
                round(y * unit),
                round((x + w) * unit) - 1,
                round((y + h) * unit) - 1,
            ),
            fill=colour,
        )
    return image


def mark_svg_group(indent: str = "  ") -> str:
    return "\n".join(
        f'{indent}<rect x="{x}" y="{y}" width="{w}" height="{h}"/>'
        for x, y, w, h in MARK_UNITS
    )


def write_mark_svg() -> None:
    svg = (
        '<svg xmlns="http://www.w3.org/2000/svg" width="120" height="120" '
        'viewBox="0 0 6 6" role="img" aria-label="Ansa">\n'
        f'  <g fill="currentColor">\n{mark_svg_group("    ")}\n  </g>\n</svg>\n'
    )
    (OUT / "ansa-mark.svg").write_text(svg, encoding="utf-8")


def write_icon_svgs() -> None:
    # Tile 512 px, corner radius 22.37 %, mark 56.8 % of the tile width (= 6 units
    # of 48.469 px), centred at (110.59, 110.59).
    unit = 48.469333
    origin = (512.0 - 6 * unit) / 2
    rects = "\n".join(
        f'    <rect x="{origin + x * unit:.2f}" y="{origin + y * unit:.2f}" '
        f'width="{w * unit:.2f}" height="{h * unit:.2f}"/>'
        for x, y, w, h in MARK_UNITS
    )
    icon = (
        '<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" '
        'viewBox="0 0 512 512" role="img" aria-label="Ansa">\n'
        "  <title>Ansa</title>\n"
        '  <desc>Pixel braces: the "{}" mark, set touching in Micro 5, on a dark rounded tile.</desc>\n'
        "  <defs>\n"
        '    <linearGradient id="tile" x1="0" y1="0" x2="0" y2="1">\n'
        '      <stop offset="0" stop-color="#262626"/>\n'
        '      <stop offset="1" stop-color="#101010"/>\n'
        "    </linearGradient>\n"
        '    <linearGradient id="edge" x1="0" y1="0" x2="1" y2="1">\n'
        '      <stop offset="0" stop-color="#4a4a4a"/>\n'
        '      <stop offset="1" stop-color="#0a0a0a"/>\n'
        "    </linearGradient>\n"
        "  </defs>\n\n"
        "  <!-- Tile: 22.37% corner radius, the Windows 11 square-tile proportion. -->\n"
        '  <rect x="0" y="0" width="512" height="512" rx="114.5" fill="url(#tile)"/>\n'
        '  <rect x="0" y="0" width="512" height="512" rx="114.5" fill="none" stroke="url(#edge)" stroke-width="4"/>\n\n'
        "  <!-- The mark: a 6x6 unit grid, mark width 56.8% of the tile, centred. -->\n"
        '  <g fill="#f7f7f7">\n'
        f"{rects}\n"
        "  </g>\n"
        "</svg>\n"
    )
    (OUT / "ansa-icon.svg").write_text(icon, encoding="utf-8")

    # Social card: same tile geometry, reused at 192 px. Replace whatever mark
    # rects sit in the tile-mark group so the rewrite stays idempotent.
    social_path = OUT / "ansa-social.svg"
    social = social_path.read_text(encoding="utf-8")
    group = social.index('<g fill="#f7f7f7">')
    start = social.index("\n", group) + 1
    end = social.index("      </g>", start)
    social = (
        social[:start]
        + "\n".join(
            f'        <rect x="{origin + x * unit:.2f}" y="{origin + y * unit:.2f}" '
            f'width="{w * unit:.2f}" height="{h * unit:.2f}"/>'
            for x, y, w, h in MARK_UNITS
        )
        + "\n"
        + social[end:]
    )
    social = social.replace("&gt;&gt;", "{}")
    social_path.write_text(social, encoding="utf-8")


def check_mark() -> bool:
    covered = sum(w * h for _, _, w, h in MARK_UNITS)
    ok = True
    if covered != MARK_CELLS:
        print(
            f"mark table covers {covered} of {MARK_CELLS} inked units", file=sys.stderr
        )
        ok = False
    cells = set()
    for x, y, w, h in MARK_UNITS:
        if not (0 <= x and 0 <= y and x + w <= GRID_W and y + h <= GRID_H):
            print(f"unit rect {(x, y, w, h)} leaves the grid", file=sys.stderr)
            ok = False
        for cx in range(x, x + w):
            for cy in range(y, y + h):
                if (cx, cy) in cells:
                    print(f"unit rect {(x, y, w, h)} overlaps another rect", file=sys.stderr)
                    ok = False
                cells.add((cx, cy))
    if ok:
        print(f"mark geometry ok: {len(MARK_UNITS)} rects, {covered}/{GRID_W * GRID_H} grid units inked")
    return ok


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify the mark table still covers the 6x6 grid without overlap",
    )
    parser.add_argument(
        "--source",
        type=Path,
        default=DEFAULT_SOURCE,
        help="directory holding dark-icon.png, light-icon.png, dev-icon.png and alpha-icon.png",
    )
    args = parser.parse_args(argv)

    if not check_mark():
        return 1
    if args.check:
        return 0

    OUT.mkdir(parents=True, exist_ok=True)
    icons = {key: load_source(args.source, key) for key in SOURCES}

    # Neutral stable icons: dark is the executable's primary icon, light is the
    # light-appearance variant.
    for size in DARK_LADDER:
        resized(icons["dark"], size).save(OUT / f"ansa-{size}.png", optimize=True)
    write_ico(icons["dark"], OUT / "ansa.ico")

    for size in THEMED_LADDER:
        resized(icons["light"], size).save(OUT / f"ansa-light-{size}.png", optimize=True)
    write_ico(icons["light"], OUT / "ansa-light.ico")

    # Channel icons: dev (blueprint blue) and alpha (blueprint orange).
    for key in ("dev", "alpha"):
        for size in THEMED_LADDER:
            resized(icons[key], size).save(OUT / f"ansa-{key}-{size}.png", optimize=True)
        write_ico(icons[key], OUT / f"ansa-{key}.ico")

    # Rounded tile variants used by docs/brand surfaces.
    resized(icons["dark"], ROUNDED_ICON_SIZE).save(
        OUT / "ansa-icon-dark-rounded.png", optimize=True
    )
    resized(icons["light"], ROUNDED_ICON_SIZE).save(
        OUT / "ansa-icon-light-rounded.png", optimize=True
    )

    draw_mark(MARK_SIZE, MARK_LIGHT).save(OUT / "ansa-mark-dark.png")
    draw_mark(MARK_SIZE, MARK_DARK).save(OUT / "ansa-mark-light.png")

    write_mark_svg()
    write_icon_svgs()

    print(
        "wrote the icon ladders, ansa.ico, ansa-light.ico, ansa-dev.ico, "
        "ansa-alpha.ico, rounded tiles, mark variants and SVGs"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
