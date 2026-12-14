# Development

Setting up, running, testing and debugging Ansa. Contribution rules and review
expectations are in [CONTRIBUTING.md](../CONTRIBUTING.md); this page is the
mechanical part.

- [Set up](#set-up)
- [Run it](#run-it)
- [Test it](#test-it)
- [The validation gate](#the-validation-gate)
- [Python tooling](#python-tooling)
- [Where the code is](#where-the-code-is)
- [Debugging](#debugging)
- [Working on the Linux and macOS paths](#working-on-the-linux-and-macos-paths)
- [Before you push](#before-you-push)

## Set up

```powershell
rustup toolchain install 1.100.1 --component rustfmt clippy
cargo fetch --locked
cargo build --locked -p ansa-desktop
```

Prerequisites and the SDK/resource-compiler details are in
[BUILDING.md](BUILDING.md). Python 3.11+ is needed only for the validators and
release scripts (standard library only).

## Run it

```powershell
cargo run --locked -p ansa-desktop                  # the launcher
cargo run --locked -p ansa-cli -- doctor            # platform/catalog/storage report
cargo run --locked -p ansa-cli -- search terminal
cargo run --locked -p ansa-cli -- calc "10 km to mi"
```

`ansa doctor` is the fastest way to see whether discovery, storage and the emoji
dataset are healthy on your machine. It opens (and may migrate) the database you
point it at, so use `--data-dir` with a scratch copy if you care about the
contents.

An isolate profile for experiments:

```powershell
$env:ANSA_DATA_DIR = "$env:TEMP\ansa-dev"
cargo run -p ansa-desktop
```

## Test it

| Command | Covers |
|---|---|
| `cargo test --workspace --locked` | unit + integration tests across every crate |
| `cargo test --workspace --doc --locked` | doctests |
| `cargo run -p ansa-desktop -- --smoke-test` | native startup: opens a real window, verifies, exits |
| `cargo run -p ansa-desktop -- --interaction-smoke-test` | synthetic keyboard journey through modes, panels, appearance and geometry (debug only) |
| `cargo test -p ansa-clipboard --lib -- --ignored` | native clipboard protocol tests (require a desktop session) |

Focused iteration is normal:

```powershell
cargo test -p ansa-search --locked
cargo test -p ansa-storage --test storage --locked -- --nocapture
```

Tests that touch the real desktop (clipboard protocol, live window enumeration)
are `#[ignore]`d on purpose: they are not meaningful headless and CI does not run
them silently. If you enable them, say so in your pull request.

## The validation gate

```powershell
pwsh -File scripts/validate.ps1                 # fmt, tests, doctests, clippy, build, python checks
pwsh -File scripts/validate.ps1 -Offline        # same, no network
pwsh -File scripts/validate.ps1 -NativeSmoke    # also opens the native smoke windows
```

This is the same set CI runs, minus the Linux-only X11 fixtures. It finishes with
a reminder that the dependency inventory is a lockfile artifact, not a legal
review — and that native accessibility gates are still open.

## Python tooling

| Script | Purpose |
|---|---|
| `scripts/dependencies/inventory.py [--check]` | Generate or verify the Cargo.lock + SPDX inventory |
| `scripts/reference/validate_reference.py` | Validate the reference planning ledger schema |
| `scripts/platform_acceptance_gate.py --check` | Validate the native acceptance evidence ledger |
| `scripts/release/version.py [--check] [--tag]` | Prove `VERSION`, Cargo and the git tag agree |
| `scripts/release/notes.py --version X` | Extract the CHANGELOG section for release notes |
| `scripts/release/package.ps1` | Build, sign (optional), package, checksum, installer |
| `scripts/build/native_smoke.py` | Headless startup smoke runner used by CI |
| `scripts/linux/*.sh` | X11/Sway fixtures (require a Linux desktop or WSL with a display) |

Tests for the tooling:

```powershell
python -m unittest discover -s scripts -p test_platform_acceptance_gate.py -v
python -m unittest discover -s scripts/dependencies/tests -v
python -m unittest discover -s scripts/release/tests -v
python -m unittest discover -s scripts/build/tests -v
```

## Where the code is

```
apps/desktop        process entry point + Windows icon/version resource (build.rs)
apps/cli            the same core without a window
crates/domain       identities, command vocabulary, typed errors        (no I/O)
crates/search       tiered ranking + golden corpus
crates/core         Engine: query, results, selection, action panel
crates/registry     prepare/authorize/execute/reconcile for every kind
crates/coordinator  bounded provider fan-out, caller-driven clock
crates/storage      one-writer SQLite, migrations, backup/restore, lock
crates/quicklinks   quicklink model + policies (inert output)
crates/emoji        embedded licensed dataset + search
crates/onboarding   first-run journey model
crates/snippets     snippet records + expansion + checked insertion
crates/scripts      script records + supervised execution
crates/vault        DPAPI/Keychain/Secret Service sealing
crates/clipboard    capture, filtering, sealed history, insertion
crates/tools        frozen Tool contract (no executor ships)
crates/platform-api host contract
crates/platform-windows  the implemented host adapter
crates/ui-components     owned GPUI widgets (text input, theme)
crates/ui-gpui      desktop shell: window, home, surfaces, routing
crates/alpha        composition root (DailyDriver) + deterministic harness
```

[docs/ARCHITECTURE.md](ARCHITECTURE.md) explains the invariants and the request
path; read it before adding a crate or a platform call.

UI work is one file per surface under `crates/ui-gpui/src/`: `home.rs` (home and
settings), `clipboard_surface.rs`, `snippet_surface.rs`, `script_surface.rs`,
`window_surface.rs`, `collection_surface.rs`, with routing in `shell.rs`,
`input.rs`, `navigation.rs` and `dispatch.rs`. Surfaces use GPUI Kit components
(`gpui-kit` / `gpui-component`); `component_theme.rs` maps the Oxocarbon palette
onto the component theme, and `launcher_view.rs` holds the shared button, empty
state and action-panel helpers.

## Debugging

- **Logs**: `%LOCALAPPDATA%\Ansa\alpha\logs\desktop.log` and `ansad.log` (the
  directory appears once something has been logged). They record decisions and
  failures, never query or clipboard content.
- **Status line**: the launcher keeps the reason for a denied or unverified
  action visible instead of dismissing. That text is usually the fastest clue.
- **`ansa doctor`**: platform, catalog counts (classic/packaged/broken), storage
  schema version, dataset metadata.
- **Fixture profile**: set `ANSA_DATA_DIR` to a scratch path so you can corrupt,
  delete or reset it without touching your real data.
- **Screenshots of a synthetic run**: `ANSA_UI_SMOKE_CAPTURE=<filter>` makes the
  interaction smoke pause on matching stages and print `ANSA_CAPTURE <name>`;
  `scripts/capture-setup-surface.ps1` drives the first-run setup and writes one
  PNG per step, and `scripts/installer-preview/` compiles a throwaway wizard so
  the installer pages can be photographed without installing anything.
- **Windows geometry**: native window rectangles are read back with
  `GetWindowRect` (PowerShell + P/Invoke) in verification scripts under
  `scripts/`; a screenshot alone does not prove a resize.

## Working on the Linux and macOS paths

The adapters exist and are compile-checked; they are not supported platforms
([KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md)). If you work on them:

- Linux desktop build packages are listed in
  [build/linux-compatibility.md](build/linux-compatibility.md).
- X11 fixtures need `xvfb`, `openbox`, `xdotool` and `xterm`; the CI job in
  `.github/workflows/ci.yml` shows the exact combination.
- WSL 2 notes: [build/linux-wsl.md](build/linux-wsl.md).
- Wayland window operations depend on the compositor; report what you tested on,
  not what the protocol allows.

## Before you push

1. `cargo fmt --all`
2. `pwsh -File scripts/validate.ps1 -Offline`
3. `python scripts/release/version.py --check` if you touched a version
4. `python scripts/dependencies/inventory.py` if you touched `Cargo.toml`
5. Update the docs the change makes stale — including
   [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) when you close a gap, and
   `CHANGELOG.md` under `[Unreleased]`.

A pull request that says "tests not run on real hardware" is welcome. One that
says "works" without saying how it was checked is not.
