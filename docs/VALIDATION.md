# Validation — 0.1.0-alpha.1 packaging changes

What was actually executed, on what, with what result. Recorded
2026-12-11T20:37Z on commit `01e9b60` plus this working tree. Nothing here was
inferred, and a check that did not run is listed as not run.

## Environment

| | |
|---|---|
| Host | Windows 11 Home Single Language, 10.0.26300 |
| CPU / RAM / GPU | Intel Core i5-12450H (8C/12T) / 15.6 GB / Intel UHD Graphics |
| Toolchain | rustc 1.99.1 (58cf8f9c3 2026-10-13) — the `rust-toolchain.toml` pin |
| Python | 3.12 (repository tooling, stdlib only) |
| Installer | Inno Setup 6 (`ISCC.exe` 6.x, per-user install at `%LOCALAPPDATA%\Programs\Inno Setup 6`) |

## Rust workspace

| Check | Command | Result |
|---|---|---|
| Formatting | `cargo fmt --all -- --check` | clean after `cargo fmt --all` |
| Lints | `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | exit 0; one pre-existing `proc-macro-error2` future-incompatibility note |
| Unit + integration | `cargo test --workspace --lib --bins --tests --locked --offline` | **40 test binaries, 976 passed, 0 failed, 9 ignored**, 1 m 12 s (warm build) |
| Doctests | `cargo test --workspace --doc --locked --offline` | exit 0; the one ignored doctest is the documented `text_input` example |
| Desktop build | `cargo build -p ansa-desktop --locked --offline` | exit 0 |
| Release build | `cargo build --release --locked -p ansa-desktop` | exit 0, 6 m 32 s from cold (thin LTO, 1 CGU) |

The 9 ignored tests are the documented native-desktop ones (real clipboard
protocol, live window enumeration, the manual clipboard probe). They are not
silently skipped by CI; they are excluded from a headless run on purpose.

## Native launcher

| Check | Command | Result |
|---|---|---|
| Startup smoke (dev) | `cargo run -p ansa-desktop -- --smoke-test` | exit 0: window created, two frame callbacks reached |
| Interaction journey (dev) | `cargo run -p ansa-desktop -- --interaction-smoke-test` | exit 0, **102 synthetic stages**; native HWND geometry anchor `[550, 220, 820, 592]` stable across compact/expanded/home/action-panel stages |
| Startup smoke (installed build) | `<install dir>\ansa-desktop.exe --smoke-test` with an isolated `ANSA_DATA_DIR` | exit 0; created its profile in the isolated directory |

The interaction smoke does not simulate a physical keyboard, a real IME, a
screen reader, a global-hotkey press or an external process launch. It is a
regression net, not acceptance.

## Release tooling

| Check | Command | Result |
|---|---|---|
| Version invariant | `python scripts/release/version.py --check` | `0.1.0-alpha.1 (Windows 0.1.0.0); Cargo workspace agrees` |
| Tag mismatch is rejected | `python scripts/release/version.py --check --tag v0.1.0` | exit 1 with the expected message |
| Version tooling tests | `python -m unittest discover -s scripts/release/tests` | 10 tests, OK |
| Dependency inventory | `python scripts/dependencies/inventory.py --check` | 765 packages, 65 not observed for the declared CI targets — **was failing before this change** (stale inventory), now current |
| Inventory tooling tests | `python -m unittest discover -s scripts/dependencies/tests` | OK |
| Build helper tests | `python -m unittest discover -s scripts/build/tests` | OK |
| Acceptance-gate tests | `python -m unittest discover -s scripts -p test_platform_acceptance_gate.py` | OK (1 skipped) |
| Acceptance gate | `python scripts/platform_acceptance_gate.py --check` | `Ledger valid; 0/8 profiles have recorded native acceptance` |

## Package

`pwsh -File scripts/release/package.ps1 -RequireInstaller -SmokeTest -Offline`
on a warm release build:

| Artifact | Bytes | Notes |
|---|---|---|
| `ANSA-Setup-0.1.0-alpha.1-x64.exe` | 6,508,384 | Inno Setup 6, per-user, `PrivilegesRequired=lowest`, `>>` icon |
| `ANSA-0.1.0-alpha.1-x64-portable.zip` | 6,686,243 | entries written with forward slashes |
| `ANSA-0.1.0-alpha.1-sbom.spdx.json` | 1,464,148 | SPDX 2.3-style inventory |
| `SHA256SUMS.txt` | 304 | three artifacts, lower-case hex |
| `release-manifest.json` | 905 | version, commit, dirty flag, `signed: false`, toolchain, per-artifact hashes |

Metadata read back from the produced files:

```
ansa-desktop.exe     ProductName=Ansa  ProductVersion=0.1.0-alpha.1  CompanyName=Ansa contributors
ANSA-Setup-*.exe     ProductName=Ansa  ProductVersion=0.1.0.0 (numeric field)
```

`[System.Drawing.Icon]::ExtractAssociatedIcon(...)` on the release executable
returns a 32×32 icon, which proves the `ICON` resource linked rather than being
silently skipped.

## Install and uninstall drill

Executed on this machine with an isolated target directory and an isolated data
directory (so nothing touched the real profile):

| Step | Command | Result |
|---|---|---|
| Silent install | `ANSA-Setup-0.1.0-alpha.1-x64.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /TASKS="" /DIR=<scratch>\Ansa` | exit 0; 8 files staged |
| Uninstall registration | `HKCU:\...\Uninstall` query | `Ansa 0.1.0-alpha.1`, `DisplayVersion=0.1.0-alpha.1`, `InstallLocation` = the chosen directory |
| Start Menu entry | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Ansa` | `Ansa.lnk`, `Uninstall Ansa.lnk` present |
| Run installed binary | `ansa-desktop.exe --smoke-test` | exit 0, real window, first frames presented |
| Silent uninstall | `unins000.exe /VERYSILENT` | exit 0; program directory removed |
| Data preserved | `<scratch>\data` after uninstall | `user-marker.txt` and the created `ansa.sqlite*` survived, as designed |

**What this does not prove:** a clean machine that never had a Rust toolchain,
an in-place upgrade from an earlier build, a machine with an existing running
instance at install time, or a non-default Windows profile layout. Those remain
open gates.

## Performance and size

See [PERFORMANCE.md](PERFORMANCE.md) for method and hardware. Headline numbers
from this build:

| Metric | Value |
|---|---|
| Startup (`--smoke-test`, 3 runs) | 1,106 / 1,021 / 2,061 ms |
| Idle working set | 60.5–61.2 MB (private 71.8–71.9 MB), 41–42 threads |
| Idle CPU | 3.44 % of one core (0.29 % of 12) |
| `index_bench` p50/p95/p99 | 2,294 / 2,634 / 2,916 µs |
| `provider_bench` p50/p95/p99 | 2,892 / 9,345 / 9,830 µs |
| Release executable | 15,623,680 bytes (14.9 MiB) |
| Installer | 6.25 MiB |

Final artifact checksums (`dist/SHA256SUMS.txt`):

```
3b30fde943e1f97a90f0977539a949c30e9c897894b8933dc0e94f150afc5a4a  ANSA-Setup-0.1.0-alpha.1-x64.exe
c1a508c5b88794494f2d801a60573f3c3c132e747a3c4403d4962c42ea77c59b  ANSA-0.1.0-alpha.1-x64-portable.zip
b0070ff89f07fbdde8d747c38e9833ff049b91963b604d5650780b7271b69845  ANSA-0.1.0-alpha.1-sbom.spdx.json
```

The icon in both binaries was read back with
`[System.Drawing.Icon]::ExtractAssociatedIcon()` and matches the `>>` mark in
`assets/branding/ansa.ico` (`python scripts/brand/render-icons.py --check`).

## Not run

- Remote CI on GitHub Actions (workflows updated locally; the run is remote
  evidence and is not claimed here).
- The `release.yml` workflow end to end: it needs a real tag push.
- Any macOS or Linux native check; those adapters are unchanged by this work.
- Screen-reader, physical IME, focus-restoration and long-session leak checks.
- `cargo audit` / `cargo deny`: not wired into CI yet.
