# Third-party notices

Ansa is licensed under Apache-2.0 (see [LICENSE](LICENSE)). It is built with
third-party open-source software, fonts and icons. This file records what is
included and under which terms. It is a notice list, **not a legal review**.

## Generated inventory

The authoritative, machine-readable list is generated from `Cargo.lock` and
checked in CI:

- `docs/build/dependency-inventory.md` — human-readable
- `docs/build/dependency-inventory.spdx.json` — SPDX 2.3-style document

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
| Geist Sans / Geist Mono (v1.9.2) | <https://github.com/vercel/geist-font/releases/tag/v1.9.2> | SIL Open Font License 1.1 — `crates/ui-rune/assets/fonts/OFL.txt` |
| Micro 5 (v1.001) | <https://github.com/scfried/soft-type-micro> | SIL Open Font License 1.1 — same OFL text; used for the `{}` app mark and wordmark |

## Bundled icons

| Asset set | Source | License |
|---|---|---|
| Launcher interface icons | Lucide (<https://lucide.dev>) | ISC — `crates/ui-rune/assets/icons/LICENSE` |
| Additional interface icons | Rust/UI (<https://github.com/maxwllms/rust-ui>) | MIT — `crates/ui-rune/assets/icons/RUST-UI-LICENSE` |

## Embedded data

| Data | Source | Terms |
|---|---|---|
| Emoji and symbol dataset (139 entries, Unicode 16.0) | Unicode Character Database | Unicode License v3 — `crates/emoji/data/LICENSE` (the dataset is pinned by version and checksum; see `crates/emoji/data/README.md`) |

## UI and rendering

The launcher interface is built with **Rune** (<https://github.com/anomalyco/rune>)
by Anomaly, licensed under the MIT License. Rune is pulled from its Git
repository at a pinned revision recorded in `Cargo.lock` and the generated
dependency inventory above.

## Application icon and brand assets

`assets/branding/` contains artwork created for this project. The Ansa mark is the
`{}` glyphs of **Micro 5** set touching (Soft Type Project, SIL Open Font License 1.1 — the same
`OFL.txt` that covers the bundled fonts), rendered as the application icon and
social card. The OFL permits rendering glyphs into artwork, including logos; see
[`assets/branding/README.md`](assets/branding/README.md) for the geometry and the
regeneration script. No Raycast, Spotlight, Alfred or other launcher code, assets
or icons are included.

## Notice requirements when redistributing

If you redistribute Ansa or a build derived from it, keep this file, `LICENSE`,
the inventory files and the per-directory license files listed above with the
binaries. The release archive includes `LICENSE`, this file and the SBOM.