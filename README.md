<img src="assets/branding/ansa-128.png" width="72" height="72" alt="Ansa">

# Ansa

**A little less friction. A little more flow.**

Ansa is a free, open-source keyboard launcher for Windows. Press `Ctrl+Space`,
type, press `Enter`. It is written in Rust with a native renderer ÔÇö no webview,
no account, and no cloud dependency for anything it does locally.

[![CI](https://github.com/abhiroopc84/ansa/actions/workflows/ci.yml/badge.svg)](https://github.com/abhiroopc84/ansa/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
![Windows 11 x64](https://img.shields.io/badge/platform-Windows%2011%20x64-0078D4)

> **Status: alpha (`0.1.0-alpha.1`).** Windows 11 x64 is the only tested
> platform. Builds are not code-signed and there is no auto-update. This page
> describes what the software does today, not what it will do.

## What it does

- **Application search that does not guess.** Results come from a deterministic
  tiered ranker (exact, prefix, token, fuzzy) over a golden relevance corpus.
  Your Start Menu and packaged apps are discovered locally, and broken shortcuts
  are reported instead of silently vanishing.
- **A home screen that is useful before you type.** Currently running apps, your
  ordered favourites, learned suggestions and a few first-use commands.
- **Real confirmation for real actions.** Launching an application or a
  quicklink goes through a typed command/action registry: opaque references,
  kind capabilities, explicit confirmation, and reconciliation instead of a
  blind retry when the outcome is uncertain.
- **A calculator that stays offline.** `=12*(3+4)`, `=240*15%`, `=10 km to mi`,
  `=2^10`. Typed errors, no shell evaluation. A search for `7-Zip` stays a
  search.
- **Clipboard history, sealed at rest.** Text and images, searchable, with pause
  and private mode. Sealed with Windows DPAPI; links are previewed locally
  instead of shipping your history anywhere.
- **Snippets, scripts and window actions.** Store the text you retype; keep the
  commands you keep looking up; move, resize, focus or close the window you are
  looking at.
- **Emoji search** over a licensed Unicode 16.0 dataset.
- **Keyboard only.** Arrows or `Ctrl+N`/`Ctrl+P`, `Ctrl+K` for the action panel,
  `Tab` to reach footer controls, `Escape` to leave one layer at a time ÔÇö or a
  single tap of the Windows key, if you enable it in Settings.

## Build and run

Prerequisites: Rust 1.100.1 (`rust-toolchain.toml` pins it), the Visual Studio
C++ Build Tools with the Windows SDK (linker and `rc.exe`), and Python 3.11+ for
the repository tooling. The icons and fonts the binary embeds are already in
`assets/` and `crates/ui-gpui/assets/`.

```powershell
rustup toolchain install 1.99.1 --component rustfmt clippy
cargo run --locked -p ansa-desktop       # the launcher
cargo test --workspace --locked          # what CI runs
cargo clippy --workspace --all-targets --locked -- -D warnings
pwsh -File scripts/validate.ps1          # the full local gate
```

Application data lives in `%LOCALAPPDATA%\Ansa\alpha`. Nothing is written
outside that directory, and removing the binary does not remove it, so
favourites, snippets and quicklinks survive a reinstall.

On first launch the launcher opens its setup card: choose a shortcut, then
finish or try opening an app. Run `Start Setup` again later to change it.

### System requirements

| | |
|---|---|
| OS | Windows 11 x64 (tested). Windows 10 is not tested. ARM64 runs the x64 build under emulation and is not tested. |
| Graphics | A Direct3D-capable GPU and driver; glass needs Windows 11 transparency effects |
| Disk | ~15 MB built |
| Privileges | Standard user. Ansa never requires administrator rights. |
| Network | Optional. Only link previews make a request, and only to the host of the link. |

## Quick start

```
Ctrl+Space      show or hide the launcher
Win (tap)       show or hide the launcher, when enabled in Settings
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
to enter those surfaces, and `About Ansa` or `Settings` for the panels.

## Privacy and security

- **No account, no telemetry, no analytics, no crash reporting.** Query text is
  not logged and never leaves the machine.
- **One outbound path:** link preview fetches the URL of a copied or selected
  link ÔÇö public HTTP(S) hosts only, bounded timeouts and sizes, private and
  loopback hosts refused on the first request and every redirect.
- **Secrets have one store:** DPAPI on Windows, Keychain on macOS, Secret
  Service on Linux, with XChaCha20-Poly1305. No plaintext fallback. It is
  user-bound, not passphrase-bound ÔÇö see [PRIVACY.md](PRIVACY.md).
- **No shell construction from metadata.** Applications are launched by passing
  one validated path to the shell; quicklinks never invoke a shell.
- Vulnerabilities: [SECURITY.md](SECURITY.md) ÔÇö report privately through GitHub
  Security Advisories, not in a public issue.

## Status

Ansa is a real launcher with real gaps. What is verified in this tree, on
Windows, with Rust 1.100.1:

- `cargo test --workspace --locked` ÔÇö 976 passed, 0 failed, 9 ignored across 40 binaries
- `cargo clippy --workspace --all-targets -- -D warnings` ÔÇö clean
- native startup smoke and a 102-stage synthetic interaction journey ÔÇö pass
- ranking path: 10k-command corpus, p95 Ôëê 2.6 ms (query/ranking cost, not
  end-to-end input latency)

What is **not** verified, and is therefore not claimed: screen-reader support,
physical IME behaviour, two consecutive weeks of daily use, macOS/Linux native
acceptance, in-place upgrade on a clean machine, and any performance parity with
other launchers.

## Roadmap

The next gate is a two-week dogfood with a clean-machine install, accessibility
evidence and persisted ranking. [ROADMAP.md](ROADMAP.md) is ordered by what
blocks a stable release, and it has no invented dates.

## Contributing

Bug reports and tests are the most valuable contributions right now. Start with
[CONTRIBUTING.md](CONTRIBUTING.md), the [Code of Conduct](CODE_OF_CONDUCT.md)
and [SUPPORT.md](SUPPORT.md). Good first issues are labelled `good first issue`
and are scoped to one crate.

CI runs formatting, clippy, the workspace tests and doctests, the dependency
inventory, the reference ledger and the native platform acceptance gate on
Windows, macOS and Linux.

## Layout

`apps/desktop` ┬À `apps/cli` ┬À `crates/{domain,search,core,registry,coordinator,storage,quicklinks,emoji,onboarding,alpha,platform-api,platform-windows,ui-components,ui-gpui,clipboard,snippets,scripts,vault,tools}`

## License

Apache-2.0 ÔÇö see [LICENSE](LICENSE). The bundled fonts, icons and emoji dataset
carry their own licenses, recorded in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md);
upstream GPUI example attribution is in `crates/ui-components/THIRD_PARTY.md`. No
Raycast, Spotlight or Alfred code or assets are included.
