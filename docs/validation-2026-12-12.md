# Historical UI renderer / Rust 1.100.1 migration validation — 2026-12-12

> **Historical record:** the desktop UI is now Rune (`crates/ui-rune`). This
> record documents the earlier renderer migration that preceded the Rune UI.

**Automated gates: GREEN on Windows locally and in hosted CI at
`ca94fe8` (windows-latest, macos-latest, ubuntu-latest — including the
X11 Openbox fixtures and native smoke). The pre-existing human
acceptance gates (real IME, screen reader) remain OPEN.**
Every command below exited 0 except the first Clippy run, whose two errors
were fixed in this change and re-verified.

## Environment and worktree

- Worktree: `E:\work\ansa`, historical migration branch from `main`
  (`0933e11`). Windows x86_64 host. Python for tooling checks was the
  official embeddable CPython 3.14.11 from `python.org`, run from a temp
  directory; no system Python was installed.
- Toolchain: the repository pin was bumped from Rust `1.99.1` to `1.100.1`
  following `docs/build/toolchain.md` (`rust-toolchain.toml`,
  `RUST_VERSION` in `.github/workflows/ci.yml`, this record family, and
  workspace `rust-version = "1.100"`). The bump is required, not cosmetic:
  `the earlier renderer macro crate` uses `str::trim_prefix`, unstable on `1.99.1`
  (`error[E0658]`), stable on `1.100.1`.

```text
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
```

## Changes validated

- Workspace renderer pin `=0.2.2` -> `=0.3.0`, plus the renderer platform crate `=0.3.0`;
  `ansa-ui-rune` depends on the renderer platform crate and `run()` now starts via
  `rune_platform::application()`.
- `upstream-candidate` feature (already written for a pinned newer-the earlier renderer
  experiment) is now the default in `ansa-ui-rune` and the removed components crate;
  the pre-0.3 branches behind it are unreachable by default and not built
  in CI (dead until the cleanup follow-up deletes them).
- the earlier renderer 0.3 API adaptations: removed the manual `IntoElement` impl for
  `DocumentElement` (blanket impl now covers `Element` types); `role()`
  call sites use stateful `.id(...)` divs; `ScrollHandle::max_offset()`
  `.height` -> `.y`; `on_scroll_wheel`/`ScrollWheelEvent` renamed to
  `on_scroll`/`ScrollEvent`; window startup moved into a spawned task
  (`cx.open_window` returns a `Task` in 0.3) with `move` captures and
  `AsyncApp` `quit`/`activate` via `cx.update(...)`; two
  `explicit_auto_deref` clippy errors in the accessibility branches fixed.
- Linux `libc`/`xattr` pin retired: the earlier renderer 0.3 removed the
  the old renderer HTTP client -> `zed-async-tar` -> `xattr` chain from `Cargo.lock`
  (see `docs/build/linux-compatibility.md`, "Retired" section, and the
  updated `test_linux_compat.py` guard in the same change).
- Dependency inventory regenerated for the new lockfile.

## Commands and outcomes

| Command | Result |
|---|---|
| `cargo +1.100.1 fetch --locked` | exit 0 |
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | exit 0 (first run: 2 `explicit_auto_deref` errors in `ui-components`, fixed; `cargo::unused_dependencies` manifest warnings remain warnings, not errors) |
| `cargo test --workspace --lib --bins --tests --locked --offline` | exit 0; every test binary `test result: ok`, 0 failed |
| `cargo test --workspace --doc --locked --offline` | exit 0 |
| `cargo build -p ansa-desktop --locked --offline` | exit 0 |
| `target/debug/ansa-desktop.exe --smoke-test` | exit 0 (window created, two frame callbacks) |
| `target/debug/ansa-desktop.exe --interaction-smoke-test` | exit 0 — `97 synthetic widget/action stages passed` |
| `python scripts/dependencies/inventory.py --toolchain 1.100.1` + `--check` | exit 0 — `649 packages checked; 101 not observed for declared CI targets` |
| `python -m unittest discover -s scripts/dependencies/tests` | 31 tests OK (initial run: 4 failures — 2 stale `RUST_VERSION` constant, 2 superseded libc guard — both updated in this change) |
| `python -m unittest discover -s scripts/build/tests` | 14 tests OK |
| `cargo report future-incompatibilities --locked --offline` | no reports available on Rust 1.100.1 |

## Residuals and follow-ups

- macOS/Linux `cfg` branches were not compiled on this Windows host during
  the local run; the hosted matrix at `ca94fe8` subsequently proved them
  green on `macos-latest` and `ubuntu-latest` (Clippy, workspace tests,
  the X11 Openbox fixtures, and `native_smoke.py` under `xvfb-run` with
  software Vulkan). Two follow-up commits were needed to get there:
  `6005b49` (AsyncApp startup calls on non-Windows) and `ca94fe8` (the earlier renderer
  Linux display backends + cargo-1.100 fixture lookup), both verified in
  WSL before pushing.
- The interaction smoke printed `Ansa appearance smoke: opaque fallback
  (Cannot create live backdrop: DCOMPOSITION_ERROR_WINDOW_ALREADY_COMPOSED
  (0x88980800))` on this host while still passing all 97 stages. Whether
  glass attaches correctly in a normal interactive run needs a visual
  check; the fallback path behaved as designed (opaque, honest notice).
- Real-IME and screen-reader (NVDA/Narrator) acceptance remain open,
  unchanged by this migration.
- Cleanup follow-up: delete the `upstream-candidate` feature and the dead
  pre-0.3 branches (~90 `cfg` sites) now that 0.3 is the only pin, and
  retire the retired renderer accessibility workspace.