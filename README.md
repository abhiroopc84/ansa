<div align="center">

<a href="https://github.com/useansa/ansa"><img width="100%" alt="Ansa: your shortcut to everything. Built open. One shortcut, no account, no telemetry." src="assets/readme/github-hero.png" /></a>

### Ansa

Your shortcut to everything. Built open.

**Try it:** [**Build from source**](#build-and-run) &nbsp;&bull;&nbsp; [**Roadmap**](ROADMAP.md)

[Quick start](#quick-start) &nbsp;&bull;&nbsp; [Features](#features) &nbsp;&bull;&nbsp; [Privacy](#privacy-and-security) &nbsp;&bull;&nbsp; [FAQ](#faq) &nbsp;&bull;&nbsp; [Changelog](CHANGELOG.md) &nbsp;&bull;&nbsp; [Contributing](CONTRIBUTING.md)

[![CI](https://github.com/useansa/ansa/actions/workflows/ci.yml/badge.svg)](https://github.com/useansa/ansa/actions/workflows/ci.yml)
[![GitHub stars](https://img.shields.io/github/stars/abhiroopc84/ansa?style=flat&logo=github)](https://github.com/useansa/ansa/stargazers)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue?style=flat)](LICENSE)

</div>

> **In development.** Ansa is a free, open-source keyboard launcher for **Windows 11 x64**, and there are no published builds yet — build it from source to try it. Linux and macOS adapters are in the tree and run in hosted CI, but their native acceptance is still open — see [Roadmap](ROADMAP.md). This page describes what the software does today, not what it will do.

## Why Ansa

Ansa is a keyboard launcher for Windows. Press `Ctrl+Space`, type, press `Enter`. It is written in Rust with a native Rune renderer — no webview, no account, no telemetry, and no cloud dependency for anything it does locally.

- **Everything is one shortcut away.** Launch apps, calculate, paste from clipboard history, expand snippets, run scripts, and move windows without leaving the keyboard.
- **Native, not a wrapped web page.** A Rust core and a GPU-rendered Rune interface. Glass uses the native Windows 11 backdrop, and the same renderer-independent core drives the Windows, macOS and Linux adapters.
- **Local by default.** No sign-up, analytics, telemetry or crash reporting. Clipboard history is sealed at rest, and root search never sends a query anywhere. Official extensions installed from [useansa/extensions](https://github.com/useansa/extensions) can query their public APIs only from inside those extensions when you use them; third-party manifests cannot make requests at all.
- **Careful with real actions.** Launches, quicklinks and window actions go through a typed command/action registry with explicit confirmation and reconciliation when an outcome is uncertain. Discovered metadata never becomes a shell command.
- **AI, only when you turn it on.** Quick AI in the palette, a sealed AI Chat history window, opt-in web search, MCP tool servers with an explicit trust model, and Quick Actions for the current selection. Off by default; keys stay in the OS vault and never enter preferences, logs or backups.
- **Open source, with honest docs.** Apache-2.0, no paid tier, no company behind it. What is unverified is written down as unverified.

## Features

Replace six utilities with one shortcut. Applications, clipboard history, snippets, scripts, window layouts and an offline calculator share one search box, one Quick Bar (`Alt+1`–`Alt+5`) and one set of keybindings.

<table>
<tr>
<td width="50%" valign="middle">

### Search that does not guess

Ansa ranks applications, commands, snippets, scripts, clipboard entries and window layouts in one list. The ranker is deterministic and tiered — exact, prefix, token, then fuzzy — over a relevance corpus. Start Menu and packaged apps are discovered locally, broken shortcuts are reported instead of hidden, and favourites, running apps and learned suggestions are already on the home screen.

[Keyboard reference →](#quick-start)

</td>
<td width="50%">
<img src="assets/readme/home.png" alt="Ansa home screen with favourites, suggestions and the preview for a selected application" width="100%" />
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Clipboard history, sealed at rest

Text, images, files and links are searchable in one place, with type filters, pause and private mode. Optional local OCR makes text inside images and PDFs searchable and copyable — using Windows' built-in OCR on Windows, or local Tesseract when installed on macOS/Linux. Press `Space` for Quick Look (including audio/video previews for copied files), drag rows into other apps, and use `Copy Text`, `Copy Path`, `Open` and `Show in Folder` from the action panel. Captured items are sealed with Windows DPAPI before they touch disk. A copied link is previewed with one bounded request to that link's host — the only outbound request the launcher makes while its optional AI, web search, MCP and extension features stay off (the default).
[Privacy and security →](#privacy-and-security)

</td>
<td width="50%">
<img src="assets/readme/clipboard.png" alt="Ansa clipboard history showing an image, a link, text and files, with a preview pane" width="100%" />
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Snippets that do the typing

Save the text you retype under a keyword like `greet`, find it by keyword and press `Enter` to insert it into the app you came from. Placeholders for `{date}`, `{time}`, `{datetime}`, `{clipboard}` and `{uuid}` are filled in at expansion time, and a malformed token fails cleanly instead of pasting something unexpected.

</td>
<td width="50%">
<img src="assets/readme/snippets.png" alt="Ansa snippets surface with a greeting snippet selected and its expanded preview" width="100%" />
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Scripts, with arguments and live output

Register a program, its arguments and a working directory as a searchable command with a keyword. Ansa shows the exact command before it runs, streams stdout and stderr line by line into the launcher, and cancels the whole process tree when you stop a run. Scripts are trusted local code that runs with your privileges — not sandboxed.

[Security policy →](SECURITY.md)

</td>
<td width="50%">
<img src="assets/readme/scripts.png" alt="Ansa scripts surface showing a deploy-preview command, its arguments and output panel" width="100%" />
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Window layouts without the mouse

Snap, move, resize, focus or close the window you are looking at from the keyboard. Halves, thirds and size-and-position actions share the same search box as everything else, so arranging your screen is a few keystrokes away.

</td>
<td width="50%">
<img src="assets/readme/windows.png" alt="Ansa window layouts with Left Half selected and a layout preview" width="100%" />
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### A calculator that stays offline

Type `=12*(3+4)`, `=240*15%`, `=10 km to mi` or `=2^10`. Ansa parses expressions and units itself, returns typed errors, and never evaluates through a shell. A search for `7-Zip` stays a search; `Enter` copies a result.

[Quick start →](#quick-start)

</td>
<td width="50%">
<img src="assets/readme/calculator.png" alt="Ansa calculator showing 10 km converted to miles" width="100%" />
</td>
</tr>
<tr>
<td width="50%" valign="middle">

### Make it yours

Switch between light and dark, solid and glass, compact and expanded. Record a new global shortcut, enable a single tap of the Windows key, run Ansa as a normal desktop window, or choose which Quick Bar scopes appear. Settings shows the version you are actually running.

</td>
<td width="50%">
<img src="assets/readme/settings.png" alt="Ansa settings showing the General page with window size, global shortcut and window options" width="100%" />
</td>
</tr>
</table>

Also in the box: a sandboxed WebAssembly extension runtime with an in-app **Extension Store** that installs official extension packages from [useansa/extensions](https://github.com/useansa/extensions) on demand - WebAssembly plugins run with no imports, memory/instruction limits and host-checked capabilities - Color Picker (HEX/RGB/HSL/HSV/HWB/CMYK/OKLCH, CSS names, saved favorites), Spotify (media controls, app/web search, optional Spotify OAuth login and catalog search), GitHub (live repository/issue/PR/user/code search, your pull requests/issues/notifications/repositories via a token or GitHub CLI login) and Homebrew (search, installed/upgrades lists, install/uninstall/upgrade, doctor, cleanup) - plus your own JSON manifest commands with no third-party code running inside ansa; emoji search over a licensed Unicode 16.0 dataset; an isolated `--demo` profile that resets on every launch; and a compact mode for smaller screens.

## Quick start

| Shortcut | Action |
|---|---|
| `Ctrl+Space` | Show or hide the launcher |
| `Win` (tap) | Show or hide the launcher, when enabled in Settings |
| type | Search apps, commands, snippets, scripts, clipboard history and windows |
| `Enter` | Run the selected result |
| `Alt+1` … `Alt+5` | Clipboard, Calculator, Snippets, Scripts, Windows |
| `Ctrl+Shift+V` | Open clipboard history (default shortcut) |
| `Ctrl+Shift+Alt+V` | Paste the next clipboard entry sequentially (default shortcut) |
| `Ctrl+K` | Action panel: favourite, alias, hotkey, reorder, clipboard actions |
| `Ctrl+,` | Open Settings |
| `Ctrl+Shift+T` | Light / dark theme |
| `Ctrl+Shift+G` | Glass backdrop on / off |
| `Ctrl+Shift+H` | Toggle the home list |
| `Escape` | Close the current layer, then the launcher |
| `Ctrl+Q` | Quit |

Type `=2+2` for the calculator, `color #ff6600` for the Color Picker, or `clipboard`, `snippets`, `scripts`, `windows` or `extensions` to enter those surfaces. Extensions are documented in [docs/extensions.md](docs/extensions.md). In clipboard history, `Ctrl+P` cycles the type filter, `Ctrl+1`…`Ctrl+9` and `Ctrl+0` paste the first ten visible pinned items, `Space` opens Quick Look, `Ctrl+Enter` runs the secondary activation (swapped with `Enter` by the default-action setting), and `Alt+Up`/`Alt+Down` reorder a pinned entry. Type `About Ansa` or `Settings` for those panels. With a result selected, `Ctrl+K` opens the action panel; arrows or `Ctrl+N` / `Ctrl+P` move, `Tab` reaches footer controls, and `Escape` leaves one layer at a time.

### Command deeplinks

Select **Settings → General → Command links (ansa:)** to register Ansa as the link handler. Select a command in the launcher and choose **Actions → Copy Deeplink** to get a URL such as `ansa://command/?id=builtin%3Aabout`. Opening the link asks you to confirm before it runs. Ansa uses the command’s stable ID, so changing its alias doesn’t break the link. The command must be available in the receiving Ansa profile.

Deeplinks work with installed apps, HTTP(S) quicklinks, built-in commands, feature entry points, and enabled extensions. They carry a command ID only; scripts, snippet expansion, and individual clipboard or window actions aren’t deeplink targets. You can also pass a link directly to the `ansa-desktop` executable as its only argument. On macOS, build the app bundle with `scripts/macos/bundle.sh` (add `debug` for a debug build) so LaunchServices sees the `ansa` scheme in `CFBundleURLTypes` and can register Ansa as the link handler.

## Privacy and security

- **No account, no telemetry, no analytics, no crash reporting.** Query text is not logged and never leaves the machine. There is no cloud sync, remote configuration or background update check.
- **Outbound requests inside ansa.** Link previews fetch a copied or selected public HTTP(S) link once for title, description and artwork (private/loopback hosts refused on the first request and every redirect; bounded timeouts/sizes; session-only cache). Opening **Extensions → Browse Extensions** fetches the catalog, package JSON and pinned `extension.wasm` from `raw.githubusercontent.com/useansa/extensions` (no user data sent). WebAssembly extension code has no network imports; when its returned request passes the host's `allowed_hosts` check, ansa performs the HTTPS request. The official GitHub extension sends extension search text to `api.github.com` and uses `ANSA_GITHUB_TOKEN` or `gh auth token` when available; the official Spotify extension sends extension search text to `api.spotify.com` when you log in with Spotify (Authorization Code + PKCE through a loopback callback; tokens are sealed in the OS vault) or set `ANSA_SPOTIFY_CLIENT_ID` and `ANSA_SPOTIFY_CLIENT_SECRET` for app-only search. Tokens are never logged or written in plaintext. The official Homebrew extension can run your installed `brew` CLI when you press Enter on a shown command; `brew` itself may use the network. See [docs/extensions.md](docs/extensions.md) for exact endpoints and data sent.
- **Secrets have one store.** Clipboard items and vault payloads are sealed by the operating system: DPAPI on Windows, Keychain on macOS, and Secret Service on Linux. Keychain, Secret Service, passphrase and memory-only vault modes use XChaCha20-Poly1305. There is no plaintext fallback. Sealing is user-bound, not passphrase-bound: it protects against other user accounts, a stolen disk image or a file copy, not against malware already running as you.
- **Metadata never becomes a shell command.** Applications launch from one validated path; quicklinks never invoke a shell; the calculator has no shell evaluation; scripts and Homebrew extension commands execute a program and argument vector directly. Official extensions are sandboxed WebAssembly with no imports; third-party user manifests are declarative JSON and can only open HTTPS URLs or copy text. [docs/extensions.md](docs/extensions.md) documents the sandbox, package/manifest schema, permission display and limits.
- **Scripts are trusted local code.** They run with your privileges and are not sandboxed. Snippets are stored as plain text in the local database, so do not put secrets in them.

Read [PRIVACY.md](PRIVACY.md) for what is stored where and what leaves the device, and [SECURITY.md](SECURITY.md) for the threat model and private disclosure. Report vulnerabilities through [GitHub Security Advisories](https://github.com/useansa/ansa/security/advisories/new), never in a public issue.

## FAQ

<details>
<summary><strong>FAQ</strong></summary>
<br />

<details>
<summary>Is Ansa available on macOS or Linux?</summary>
<br />

Not as a supported build. Windows 11 x64 is the only tested platform today. macOS and Linux adapters exist in the tree and are exercised in hosted CI, but native acceptance, packaging and one distribution format per platform are still on the [roadmap](ROADMAP.md). The hero art points at where the project is going; today only Windows is supported.

</details>

<details>
<summary>Does Ansa need an account, a subscription, or an internet connection?</summary>
<br />

No. Ansa has no account, sign-in, paid tier, analytics, telemetry or crash reporting. It is free and open source under Apache-2.0, maintained by volunteers with no company behind it. Everything except optional link previews — and the AI providers, web search, MCP servers or CLI providers you explicitly configure and turn on — works offline.

</details>

<details>
<summary>What happens to my clipboard history and secrets?</summary>
<br />

Clipboard history only records while Ansa is running, can be paused, and has a private mode. Captured items are sealed with the operating system's user-bound protection before they are written to disk. Optional OCR runs locally on your device (Windows OCR or a local Tesseract install); extracted text is stored encrypted with the item and never uploaded. Password managers are excluded by default and you can exclude any application. Any process running as you can ask the OS to unseal history, and credential filtering is heuristic — do not treat the clipboard as a vault for secrets. Deleting `%LOCALAPPDATA%\Ansa\alpha` removes the history permanently. [PRIVACY.md](PRIVACY.md) has the exact details.

</details>

<details>
<summary>Does Ansa have extensions, AI, or MCP support?</summary>
<br />

Ansa has both optional surfaces, and both are explicit about their boundaries.

**AI** is built in and **off by default** (Settings → AI). When you enable it you can connect OpenAI, Anthropic, Gemini, OpenRouter, an OpenAI-compatible endpoint or local Ollama, or use a local CLI provider (Codex, Claude, Grok, OpenCode, Cursor). It adds Quick AI in the palette, a separate AI Chat history window, opt-in web search, and MCP tool servers with an explicit trust model (Ask Each Chat, Always Allow, Never Allow). Quick Actions (Settings → Quick Actions, also off by default) transform the current selection with global shortcuts. API keys and credentials live in the OS vault, and AI settings/chats are sealed and excluded from database backups.

**Extensions** are installable code: official Color Picker, Spotify, GitHub and Homebrew WebAssembly packages installed on demand from [useansa/extensions](https://github.com/useansa/extensions) and run in a no-import `wasmi` sandbox with capability-checked host actions, plus user-installed declarative JSON manifests that can only open HTTPS links or copy text. Unrestricted native plugins, third-party catalog hosting and Raycast extension compatibility are still not supported. See [docs/extensions.md](docs/extensions.md) and [crates/ai/README.md](crates/ai/README.md).

</details>

<details>
<summary>Are there builds I can download? Does Ansa update itself?</summary>
<br />

Not yet. Ansa has no published builds while it is in development, so there is nothing to download and no auto-update. Build from source to run it. Code signing and a signed, opt-in update manifest are on the roadmap.

</details>

<details>
<summary>How do I try Ansa without touching my apps or data?</summary>
<br />

Launch the desktop binary with `--demo`. Demo mode opens an isolated profile under `<data dir>/demo`, resets it on every launch, and seeds deterministic placeholder apps, clipboard items, snippets, scripts and windows. Actions are simulated and the real profile is never read or written.

</details>

<details>
<summary>What is missing right now?</summary>
<br />

Real gaps: there is no file search yet, packaged (MSIX) app switching is still open, quicklink authoring in the desktop is incomplete, and screen-reader support and physical IME behaviour are unverified. Two consecutive weeks of daily-use dogfooding, clean-machine install/upgrade evidence, code signing and auto-update are also not done. [ROADMAP.md](ROADMAP.md) lists what blocks the first stable release and what "done" means for each item.

</details>

</details>

## Status

Ansa is under active development and has no published builds yet. It is a real launcher with real gaps. CI runs formatting, Clippy, workspace tests and doctests, dependency-inventory and version checks, and native smoke checks on Windows, macOS and Linux. The repository's ranking path over a 10,000-command corpus measures p95 ≤ 2.6 ms (query/ranking cost, not end-to-end input latency).

What is **not** verified, and is therefore not claimed: screen-reader support, physical IME behaviour, two consecutive weeks of daily use, clean-machine install and upgrade, macOS/Linux native acceptance, and performance parity with other launchers. [ROADMAP.md](ROADMAP.md) is ordered by what blocks a stable release and has no invented dates.

## Build and run

There are no published builds yet; Ansa runs from source.

**Prerequisites:** Windows 11 x64, Rust 1.100.1 (pinned by `rust-toolchain.toml`), the Visual Studio C++ Build Tools with the Windows SDK (linker and `rc.exe`), and Python 3.11+ for the repository tooling. The icons and fonts the binary embeds are already in `assets/` and `crates/ui-rune/assets/`.

```powershell
rustup toolchain install 1.100.1 --component rustfmt clippy
cargo run --locked -p ansa-desktop            # the launcher
cargo run --locked -p ansa-desktop -- --demo  # isolated demo profile
cargo test --workspace --locked               # workspace tests
cargo clippy --workspace --all-targets --locked -- -D warnings
pwsh -File scripts/validate.ps1               # the full local gate
```

| | |
|---|---|
| OS | Windows 11 x64 (tested). Windows 10 and ARM64 emulation are not tested. |
| Graphics | A Direct3D-capable GPU and driver; glass needs Windows 11 transparency effects. |
| Disk | About 15 MB built. |
| Privileges | Standard user. Ansa never requires administrator rights. |
| Network | Optional. Only link previews make a request, and only to the host of the link. |
| Data | `%LOCALAPPDATA%\Ansa\alpha`. Override it with `ANSA_DATA_DIR`. |

On first launch the launcher opens its setup card: choose a shortcut, then finish or try opening an app. Run `Start Setup` again later to change it.

**Try the demo profile.** After building, run `target\debug\ansa-desktop.exe --demo`. It opens an isolated profile seeded with placeholder apps, clipboard items, snippets, scripts and windows, resets on every launch, and never reads or writes your real profile. The screenshots above were captured from that profile.

Runtime data stays in `%LOCALAPPDATA%\Ansa\alpha`. Removing the binary does not remove it, so favourites, snippets and quicklinks persist between runs. Build, CI and toolchain notes live in [`docs/build/`](docs/build/README.md).

## Contributing

Bug reports and tests are the most valuable contributions right now. Start with [CONTRIBUTING.md](CONTRIBUTING.md), the [Code of Conduct](CODE_OF_CONDUCT.md) and [SUPPORT.md](SUPPORT.md). Good first issues are labelled `good first issue` and scoped to one crate.

For anything larger than a bug fix, open an issue first and describe the behaviour you want. New crates, new dependencies, new persistence formats, and anything touching `crates/vault`, `crates/clipboard` or the update path change the trust boundary and need agreement before code. The project treats a false claim as a bug: update the docs your change makes stale, and never claim a check you did not run.

## Community

- **[Star this repo](https://github.com/useansa/ansa)**: follow along as Ansa develops
- **[GitHub Issues](https://github.com/useansa/ansa/issues)**: report bugs, request features, ask support questions
- **[Security Advisories](https://github.com/useansa/ansa/security/advisories/new)**: report vulnerabilities privately — never in a public issue
- **[Roadmap](ROADMAP.md)** and **[Changelog](CHANGELOG.md)**: see where things are going and what changed
- **[Support](SUPPORT.md)**: what to include in a report and what never to paste

There is no chat community yet. GitHub Issues is the support channel.

## License

Ansa is released under the [Apache License 2.0](LICENSE). Bundled fonts, icons and the emoji dataset carry their own licenses, recorded in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). No Raycast, Spotlight or Alfred code or assets are included.

<div align="center">
  <sub>Built in the open. Your shortcut to everything.</sub>
</div>
