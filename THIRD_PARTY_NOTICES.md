# Third-party notices

Ansa is licensed under Apache-2.0 (see [LICENSE](LICENSE)). It is built with
third-party open-source software, fonts and icons. This file records what is
included and under which terms. It is a notice list, **not a legal review**.

## Generated inventory

The authoritative, machine-readable list is generated from `Cargo.lock` and
checked in CI:

- [`docs/build/dependency-inventory.md`](docs/build/dependency-inventory.md) — human-readable
- [`docs/build/dependency-inventory.spdx.json`](docs/build/dependency-inventory.spdx.json) — SPDX 2.3-style document

Current lockfile state: **847 packages**, of which **826 are third-party** and 21
are first-party workspace members. Declared license expressions, in order of
frequency: `MIT OR Apache-2.0` (368), `MIT` (179), `Apache-2.0 OR MIT` (66),
`Apache-2.0` (66), `Unicode-3.0` (22), `Zlib OR Apache-2.0 OR MIT` (20),
`Unlicense OR MIT` (18), `BSD-3-Clause` (8), plus smaller groups. 42 entries carry
`NOASSERTION` because the manifest uses a non-SPDX or legacy form; the original
string is preserved in the inventory.

To regenerate and verify:

```sh
python scripts/dependencies/inventory.py           # rewrite both files
python scripts/dependencies/inventory.py --check   # fail if stale (CI)
```

The inventory does not cover system libraries (X11, Wayland, Vulkan, fontconfig,
Windows/macOS frameworks, the C/C++ linker), the Rust toolchain itself, or
GitHub Actions.

## Bundled fonts

| Asset | Source | License |
|---|---|---|
| Geist Sans / Geist Mono (v1.9.2) | <https://github.com/vercel/geist-font/releases/tag/v1.9.2> | SIL Open Font License 1.1 — `crates/ui-gpui/assets/fonts/OFL.txt` |
| Micro 5 (v1.001) | <https://github.com/scfried/soft-type-micro> | SIL Open Font License 1.1 — same OFL text; used only for the `>>` wordmark |

## Bundled icons

| Asset set | Source | License |
|---|---|---|
| Launcher interface icons | Lucide (<https://lucide.dev>) | ISC — `crates/ui-gpui/assets/icons/LICENSE` |
| Additional interface icons | Rust/UI (<https://github.com/maxwllms/rust-ui>) | MIT — `crates/ui-gpui/assets/icons/RUST-UI-LICENSE` |

## Embedded data

| Data | Source | Terms |
|---|---|---|
| Emoji and symbol dataset (139 entries, Unicode 16.0) | Unicode Character Database | Unicode License v3 — `crates/emoji/data/LICENSE` (the dataset is pinned by version and checksum; see `crates/emoji/data/README.md`) |

## UI component library

The launcher interface is built with **GPUI Kit 1.0.0** (`gpui-kit`,
`gpui-component`, `gpui-base` and `gpui-kit-assets`) by Longbridge, licensed
under Apache-2.0 (<https://github.com/longbridge/gpui-kit>, <https://gpui-kit.com>).
GPUI Kit's bundled icon set is Lucide (ISC). Full package license metadata is
recorded in the generated inventory above.

## Patched dependency

`gpui_platform_windows` 0.3.0 (Zed Industries, Apache-2.0) is vendored in
[`vendor/gpui_platform_windows`](vendor/gpui_platform_windows) with a documented
Windows 11 backdrop patch so GPUI's `WindowBackgroundAppearance::Blurred` uses
DWM's system acrylic material, which follows the launcher's rounded window
region. See
[`vendor/gpui_platform_windows/README.md`](vendor/gpui_platform_windows/README.md).

## Adapted code

`crates/ui-components/src/text_input.rs` adapts the single-line editor from the
GPUI `examples/input.rs` (Zed Industries, Apache-2.0). The exact scope,
modifications and upstream version are recorded in
[`crates/ui-components/THIRD_PARTY.md`](crates/ui-components/THIRD_PARTY.md).

## Application icon and brand assets

`assets/branding/` contains artwork created for this project. The Ansa mark is the
`>>` glyph of **Micro 5** (Soft Type Project, SIL Open Font License 1.1 — the same
`OFL.txt` that covers the bundled fonts), rendered as the application icon and
social card. The OFL permits rendering glyphs into artwork, including logos; see
[`assets/branding/README.md`](assets/branding/README.md) for the geometry and the
regeneration script. No Raycast, Spotlight, Alfred or other launcher code, assets
or icons are included.

## Notice requirements when redistributing

If you redistribute Ansa or a build derived from it, keep this file, `LICENSE`,
the inventory files and the per-directory license files listed above with the
binaries. The release archive includes `LICENSE`, this file and the SBOM.
