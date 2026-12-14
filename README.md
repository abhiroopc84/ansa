<img src="assets/branding/ansa-128.png" width="72" height="72" alt="Ansa">

# Ansa

**A little less friction. A little more flow.**

Ansa is a free, open-source keyboard launcher for Windows. Press `Ctrl+Space`,
type, press `Enter`. It is written in Rust with a native renderer — no webview,
no account, and no cloud dependency for anything it does locally.

[![CI](https://github.com/ansalabs/ansa/actions/workflows/ci.yml/badge.svg)](https://github.com/ansalabs/ansa/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/ansalabs/ansa?include_prereleases&label=release)](https://github.com/ansalabs/ansa/releases)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![Windows 11 x64](https://img.shields.io/badge/platform-Windows%2011%20x64-0078D4)](docs/INSTALLATION.md)

> **Status: alpha (`0.1.0-alpha.1`).** Windows 11 x64 is the only tested
> platform. The build is not code-signed, there is no auto-update, and the
> accessibility and two-week dogfooding gates are still open. Read
> [known limitations](docs/KNOWN_LIMITATIONS.md) before you install — this page
> describes what the software does today, not what it will do.

## Download

Grab the newest build from **[Releases](https://github.com/ansalabs/ansa/releases)**.

| File | What it is |
|---|---|
| `ANSA-Setup-0.1.0-alpha.1-x64.exe` | Per-user installer. No administrator rights, Start Menu entry, uninstaller. |
| `ANSA-0.1.0-alpha.1-x64-portable.zip` | Portable. Unzip anywhere and run `ansa-desktop.exe`. |
| `SHA256SUMS.txt` | Verify the download before running it (see below). |

```powershell
# Verify a download
Get-FileHash .\ANSA-Setup-0.1.0-alpha.1-x64.exe -Algorithm SHA256
```

Windows SmartScreen may warn because the binaries are unsigned. That is expected
for this build; the checksum is what you can actually verify.

## What it does

![Ansa search results](docs/alpha/screenshots/search/search-mixed.png)

- **Application search that does not guess.** Results come from a deterministic
  tiered ranker (exact, prefix, token, fuzzy) with a golden relevance corpus; on
  the held-out set top-1 is 0.897. Your Start Menu and packaged apps are
  discovered locally — 182 applications on the development machine (135 classic,
  47 packaged, 5 genuinely broken), with broken shortcuts reported instead of
  silently vanishing.
- **A home screen that is useful before you type.** Currently running apps,
  your ordered favourites, learned suggestions and a few first-use commands.
- **Real confirmation for real actions.** Launching an application or a
  quicklink goes through a typed command/action registry: opaque references,
  kind capabilities, explicit confirmation, and reconciliation instead of a
  blind retry when the outcome is uncertain.
- **A calculator that stays offline.** `=12*(3+4)`, `=240*15%`, `=10 km to mi`,
  `=2^10`. Typed errors, no shell evaluation, currencies and dates explicitly
  unsupported. A search for `7-Zip` stays a search.
- **Clipboard history, sealed at rest.** Text and images, searchable, with pause
  and private mode. Sealed with Windows DPAPI; links are previewed locally
  instead of shipping your history anywhere.
- **Snippets, scripts and window actions.** Store the text you retype; keep the
  commands you keep looking up; move, resize, focus or close the window you are
  looking at.
- **Emoji search** over a licensed Unicode 16.0 dataset. Copy, then paste — Ansa
  does not pretend a paste it could not verify succeeded.
- **Keyboard only.** Arrows or `Ctrl+N`/`Ctrl+P`, `Ctrl+K` for the action panel,
  `Tab` to reach footer controls, `Escape` to leave one layer at a time.

![Script commands](docs/alpha/screenshots/collections/scripts-populated.png)

## Install

**Installer (recommended).** Run `ANSA-Setup-<version>-x64.exe`. It installs to
`%LOCALAPPDATA%\Programs\Ansa` for the current user only, adds a Start Menu
entry, and optionally a desktop shortcut and autostart. No elevation, no
services, no machine-wide registry keys.

Your data lives separately in `%LOCALAPPDATA%\Ansa\alpha`. **Uninstalling never
deletes it**, so a reinstall keeps your favourites, snippets and quicklinks.

**Portable.** Unzip and run `ansa-desktop.exe`. Nothing is written outside the
data directory above.

Full instructions, silent-install flags and uninstall details:
[docs/INSTALLATION.md](docs/INSTALLATION.md).

Launch Ansa from the installer or run `Start Setup` in the launcher. Choose a
shortcut, then finish or try opening an app. Run `Start Setup` again to change
your shortcut.

![First-run setup](docs/alpha/screenshots/setup/setup-welcome.png)

### System requirements

| | |
|---|---|
| OS | Windows 11 x64 (tested). Windows 10 is not tested. ARM64 runs the x64 build under emulation and is not tested. |
| Graphics | A Direct3D-capable GPU and driver; glass needs Windows 11 transparency effects |
| Disk | ~15 MB installed |
| Privileges | Standard user. Ansa never requires administrator rights. |
| Network | Optional. Only link previews make a request, and only to the host of the link. |

## Quick start

```
Ctrl+Space      show or hide the launcher
type            search apps, commands, snippets, scripts, clipboard, windows
Enter           run the selected result
Ctrl+K          open the action panel (favourite, alias, hotkey, reorder)
Ctrl+Shift+T    light / dark theme
Ctrl+Shift+G    glass backdrop on / off
Ctrl+Shift+H    toggle the home list
Escape          close the current layer, then the launcher
Ctrl+Q          quit
```

Type `=2+2` for the calculator, `clipboard`, `snippets`, `scripts` or `windows`
to enter those surfaces, and `About Ansa` or `Settings` for the panels. A fuller
tour is in [docs/USER_GUIDE.md](docs/USER_GUIDE.md).

## Privacy and security

- **No account, no telemetry, no analytics, no crash reporting.** Query text is
  not logged and never leaves the machine.
- **One outbound path:** link preview fetches the URL of a copied or selected
  link — public HTTP(S) hosts only, bounded timeouts and sizes, private and
  loopback hosts refused on the first request and every redirect.
- **Secrets have one store:** DPAPI on Windows, Keychain on macOS, Secret
  Service on Linux, with XChaCha20-Poly1305. No plaintext fallback. It is
  user-bound, not passphrase-bound — see [PRIVACY.md](PRIVACY.md) for exactly
  what that means.
- **No shell construction from metadata.** Applications are launched by passing
  one validated path to the shell; quicklinks never invoke a shell.
- Vulnerabilities: [SECURITY.md](SECURITY.md) — report privately through GitHub
  Security Advisories, not in a public issue.

## Status

Ansa is a real launcher with real gaps. What was verified in this tree, on
Windows, with Rust 1.100.1 (records in [docs/VALIDATION.md](docs/VALIDATION.md)):

- `cargo test --workspace --locked` — 976 passed, 0 failed, 9 ignored across 40 binaries
- `cargo clippy --workspace --all-targets -- -D warnings` — clean
- native startup smoke (development and installed binary) and a 102-stage
  synthetic interaction journey — pass
- ranking path: 10k-command corpus, p95 ≈ 2.6 ms (query/ranking cost, not
  end-to-end input latency)
- packaged installer: built, installed silently, launched, uninstalled; user data
  preserved

What is **not** verified, and is therefore not claimed: screen-reader support,
physical IME behaviour, two consecutive weeks of daily use, macOS/Linux native
acceptance, in-place upgrade on a clean machine, and any performance parity with
other launchers. The full list is
[docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md), and the release gates are
[docs/PRODUCTION_READINESS.md](docs/PRODUCTION_READINESS.md).

## Documentation

| | |
|---|---|
| [Getting started](docs/GETTING_STARTED.md) | From download to first launch |
| [Installation](docs/INSTALLATION.md) | Installer, portable, silent install, uninstall, data |
| [User guide](docs/USER_GUIDE.md) | Every surface, shortcut and setting |
| [FAQ](docs/FAQ.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) | Common questions and fixes |
| [Architecture](docs/ARCHITECTURE.md) | Crate boundaries and the invariants behind them |
| [Development](docs/DEVELOPMENT.md) · [Building](docs/BUILDING.md) | Set up, run, test, cross-check |
| [Releasing](docs/RELEASING.md) | Versioning, packaging, signing, publishing |
| [Performance](docs/PERFORMANCE.md) | What was measured, how, and on what |
| [Privacy](PRIVACY.md) · [Security](SECURITY.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) | Data, disclosure, licenses |

Deeper engineering history stays where it was written:
[docs/implementation-status.md](docs/implementation-status.md) (slice-by-slice
status), [docs/platform-parity.md](docs/platform-parity.md) (per-platform
verification), [docs/launcher-home.md](docs/launcher-home.md) (home model and
native resize), [docs/adr/](docs/adr/) (decision records) and
[docs/alpha/known-limitations.md](docs/alpha/known-limitations.md) (the
engineering limitation record).

## Roadmap

The next gate is a two-week dogfood with a clean-machine install, accessibility
evidence and persisted ranking. See [ROADMAP.md](ROADMAP.md) — it is ordered by
what blocks a stable release, and it has no invented dates.

## Contributing

Bug reports, docs fixes and tests are the most valuable contributions right now.
Start with [CONTRIBUTING.md](CONTRIBUTING.md), the
[Code of Conduct](CODE_OF_CONDUCT.md) and [SUPPORT.md](SUPPORT.md). Good first
issues are labelled `good first issue` and are scoped to one crate.

```powershell
rustup toolchain install 1.100.1 --component rustfmt clippy
cargo test --workspace --locked          # what CI runs
cargo run --locked -p ansa-desktop       # the launcher
pwsh -File scripts/validate.ps1          # the full local gate
pwsh -File scripts/release/package.ps1   # the installer (needs Inno Setup 6)
```

Prerequisites (VS C++ Build Tools, Windows SDK, Python for the tooling) and the
`rc.exe`/icon details are in [docs/BUILDING.md](docs/BUILDING.md).

## Layout

`apps/desktop` · `apps/cli` · `crates/{domain,search,core,registry,coordinator,storage,quicklinks,emoji,onboarding,alpha,platform-api,platform-windows,ui-components,ui-gpui,clipboard,snippets,scripts,vault,tools}`

## License

Apache-2.0 — see [LICENSE](LICENSE). The bundled fonts, icons and emoji dataset
carry their own licenses, recorded in
[THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md); upstream GPUI example
attribution is in `crates/ui-components/THIRD_PARTY.md`. No Raycast, Spotlight or
Alfred code or assets are included.
