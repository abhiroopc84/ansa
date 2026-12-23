# Changelog

All notable changes to Ansa are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[semantic versioning](https://semver.org/spec/v2.0.0.html). Prerelease suffixes
(`-alpha.N`, `-rc.N`) mark builds that have not passed the release gates in
the release gate list.

`VERSION` at the repository root is the released version; `Cargo.toml` keeps the
semver core (`scripts/release/version.py --check` enforces the pair).

## [Unreleased]

### Added

- **Declarative extensions modeled on Raycast.** New `ansa-extensions` crate plus an Extensions surface with Raycast-style grouped sections, badges, swatches, preview details, Actions popup secondary actions, manager enable/disable/reload and debounced background fetches. Scoped triggers: `color `, `spotify `, `github `, `brew ` and manager `extensions`. User manifests remain inert JSON limited to HTTPS-open and copy actions; invalid or oversized manifests are skipped with warnings. State lives in `<data_dir>/extensions/state.json` (enabled map plus saved Color Picker favorites).
- **Color Picker.** HEX/RGB/HSL/HSV/HWB/CMYK/OKLCH conversions, all 148 CSS color names with closest-name lookup, tints/shades/complement, contrast details, presets and persistent saved favorites (Ctrl K Save Color / Remove from Favorites).
- **Spotify.** Playback controls through OS media integration (Windows media keys, macOS Spotify AppleScript, Linux playerctl), app/web/Liked Songs/library rows, Spotify link normalization, and optional live catalog search (tracks, albums, artists, playlists) via Client Credentials from `ANSA_SPOTIFY_CLIENT_ID` / `ANSA_SPOTIFY_CLIENT_SECRET`.
- **GitHub.** Command hub for My Pull Requests, My Issues, Notifications and My Repositories, live debounced repository/issue/PR/user/code search via `api.github.com`, direct owner/repo, `#123`, @user and URL quick-open, token resolution from `ANSA_GITHUB_TOKEN` or `gh auth token`, and secondary actions for clone URLs, repository issues and pull requests.
- **Homebrew.** Hub plus `installed`, `upgrades`, `doctor`, `cleanup`, `update`, `upgrade all`; parses `brew list --versions`, `brew list --cask --versions`, `brew outdated` and `brew search` into interactive formula/cask rows with Upgrade, Uninstall, Install and Open Page actions; argv-only supervised execution with no shell.
- **Allowlisted app links and media controls.** `ansa_platform_api::open_uri` opens `spotify:` links through native handlers on Windows, macOS and Linux while refusing web, file, script and settings schemes; `ansa_platform_api::media_control` sends the four fixed playback commands on all three platforms.
- **Extension documentation.** `docs/extensions.md` covers usage, manifest schema, limits, trust model and tests.

## [0.1.0-alpha.1] — 2026-12-12

First distributable Windows build: packaged, versioned and documented for
strangers rather than for the machine it was developed on.

### Added

- **Windows distribution.** `scripts/release/package.ps1` builds the release
  launcher, stages a portable directory, writes `ANSA-<version>-x64-portable.zip`,
  an SPDX inventory copy, `SHA256SUMS.txt` and `release-manifest.json`, and
  compiles an Inno Setup installer (the Inno Setup script): per-user, no
  elevation, Start Menu entry, optional desktop shortcut and autostart, and an
  uninstaller that leaves user data intact.
- **Executable metadata.** `apps/desktop/build.rs` embeds the application icon
  and a `VERSIONINFO` resource from `assets/branding/ansa.ico` and `VERSION`, so
  Explorer, the taskbar, Add/remove programs and the installer all report
  `Ansa 0.1.0-alpha.1 / Ansa contributors`.
- **Brand assets.** `assets/branding/` (SVG master, 1024/512/256/128/64/32 px
  PNGs, multi-size ICO).
- **Release automation.** `.github/workflows/release.yml` builds, packages,
  checksums and attaches the artifacts to a GitHub Release on a `v*` tag;
  the release notes documents the process, the tag/release invariant and the
  signing gap.
- **Public documentation set.** README rewritten as a product page, plus
  the user documentation,
  `TROUBLESHOOTING.md`, `ARCHITECTURE.md`, `DEVELOPMENT.md`, `BUILDING.md`,
  `RELEASING.md`, `PERFORMANCE.md`, `KNOWN_LIMITATIONS.md`,
  `PRODUCTION_READINESS.md` and `LAUNCH_READINESS.md`.
- **Project files.** `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SUPPORT.md`,
  `SECURITY.md` (rewritten around GitHub Security Advisories), `PRIVACY.md`,
  `ROADMAP.md`, `THIRD_PARTY_NOTICES.md`, `CHANGELOG.md`, `.editorconfig`,
  issue forms, a pull-request template, `dependabot.yml` and `CODEOWNERS`.
- **Landing page.** the landing page, a self-contained static product page for
  GitHub Pages, using real screenshots and the real release links.
- **Release-version tooling.** `VERSION`, `scripts/release/version.py` and its
  tests, wired into `scripts/validate.ps1` and CI.

### Changed

- The `About Ansa` surface now reports the real version from `VERSION` and links
  to the repository, documentation, issues, releases, license and privacy
  notice instead of describing a “foundation prototype”.
- the dependency inventory regenerated for the current
  lockfile (765 packages); the previous files were stale and CI's
  `inventory.py --check` failed.
- README's status block, feature list and boundaries now point at the shipped
  installer rather than a Cargo build.

### Fixed

- Windows binaries had no icon and no version resource: they appeared as a
  generic executable with a blank version tab in Properties, taskbar pinning and
  Add/remove programs.
- The first-run setup showed internal state names in its heading
  (`Welcome · not-started`) and a developer readout (`Keyboard focus: 1 of 3`);
  its header also clipped at the default window width. The panel now leads with
  `Step 1 of 5`, the step title and plain-language status lines.
- The application icon and wordmark did not match: the icon was a letterform,
  while the product's mark is the `>>` glyph of Micro 5. Brand assets, the
  executable icon, the installer icon and the social card are all built from that
  glyph now (`scripts/brand/render-icons.py`).
- `SECURITY.md` claimed no private disclosure channel existed, although the
  public repository supports GitHub Security Advisories.

## [0.0.9] — 2026-12-02

Pre-distribution development milestone; there was no installer and no public
release for this state.

### Added

- macOS and Linux native adapters for catalog discovery, opener, hotkeys,
  Keychain/Secret Service vault, Clipboard, and the launcher's Unix host
  lifecycle; X11 window actions verified under Xvfb + Openbox and Wayland window
  routes under nested headless Sway.
- Shared native placement model, checked best-effort focus return, and clipboard
  replay markers with rich capture and checked insertion.

### Fixed

- Wayland blur request, macOS vibrancy, Windows corner clipping and the
  glass-frame shadow gutter.
- X11 input-focus observation and lost shortcut releases; nested-settings Escape
  determinism; Unix window settings reachability.

## [0.0.8] — 2026-11-28

### Added

- Phase 2 local features: clipboard history (vault-sealed, split list/preview,
  type filters, local link previews), snippets and scripts with searchable
  surfaces, streamed script console and bounded cancellation, and window
  actions, all joined to the shared search path with keyboard modes.
- Phase 1 core launcher: catalog provider, indexed ranking path,
  Alt+Home/End and Ctrl+N/P navigation, action-panel first/last, and a
  provider-backed keyboard journey.

## [0.0.7] — 2026-11-21

### Added

- Typed command/action registry with prepare/authorize/execute/reconcile,
  opaque references, kind capabilities, pending-operation blocking and bounded
  tombstones.
- Bounded Shell Link parser, classic and packaged application discovery,
  argument-aware identity, broken-entry reporting, launch-or-switch, polling
  watcher API and safe ICO extraction.
- Deterministic provider coordinator with revisions, deadlines, quotas,
  cancellation and stable selection.
- SQLite single-writer storage with WAL, transactional migrations, verified
  backup/restore, cache separation and a single-instance lock.
- Structured quicklinks, bounded offline calculator with units, licensed
  Unicode 16.0 emoji search, and first-run onboarding state.
- DPAPI/Keychain/Secret Service vault with XChaCha20-Poly1305 sealed payloads.

## [0.0.6] — 2026-11-18

### Added

- Foundation tooling: reference planning ledger and validator, build/dependency
  inventory with SPDX output, native startup smoke gate, and the three-OS CI
  matrix.
- Oxocarbon light/dark palettes, per-pixel DirectComposition alpha, native
  Windows 11 backdrop blur, configurable input typography and Rust/UI icons.

## [0.0.5] — 2026-11-17

### Added

- Initial commit: workspace layout (`apps/`, `crates/`), native Rune UI shell, deterministic
  search, text input with IME transaction boundaries, and workspace CI.

[Unreleased]: https://github.com/abhiroopc84/ansa/compare/v0.1.0-alpha.1...HEAD
[0.1.0-alpha.1]: https://github.com/abhiroopc84/ansa/releases/tag/v0.1.0-alpha.1
