# GPUI 0.3 / Rust 1.100.1 migration validation — 2026-12-12

**Automated gates: GREEN on Windows locally and in hosted CI at
`ca94fe8` (windows-latest, macos-latest, ubuntu-latest — including the
X11 Openbox fixtures and native smoke). The pre-existing human
acceptance gates (real IME, screen reader) remain OPEN.**
Every command below exited 0 except the first Clippy run, whose two errors
were fixed in this change and re-verified.
`main` later moved to `42dac1c`; the merge into `gpui-0.3-migration` was resolved
and re-validated locally on Windows — see "Post-merge resolution" at the end.
macOS/Linux hosted CI for the merge commit is pending until it is pushed.

## Environment and worktree

- Worktree: `E:\work\ansa`, branch `gpui-0.3-migration` from `main`
  (`0933e11`). Windows x86_64 host. Python for tooling checks was the
  official embeddable CPython 3.14.11 from `python.org`, run from a temp
  directory; no system Python was installed.
- Toolchain: the repository pin was bumped from Rust `1.99.1` to `1.100.1`
  following `docs/build/toolchain.md` (`rust-toolchain.toml`,
  `RUST_VERSION` in `.github/workflows/ci.yml`, this record family, and
  workspace `rust-version = "1.100"`). The bump is required, not cosmetic:
  `gpui-macros 0.3.0` uses `str::trim_prefix`, unstable on `1.99.1`
  (`error[E0658]`), stable on `1.100.1`.

```text
rustc 1.100.1 (20ddd0171 2026-11-25)
cargo 1.100.1 (3acc79c0c 2026-11-05)
```

## Changes validated

- Workspace GPUI pin `=0.2.2` -> `=0.3.0`, plus `gpui_platform = "=0.3.0"`;
  `ansa-ui-gpui` depends on `gpui_platform` and `run()` now starts via
  `gpui_platform::application()`.
- `upstream-candidate` feature (already written for a pinned newer-GPUI
  experiment) is now the default in `ansa-ui-gpui`/`ansa-ui-components`;
  the pre-0.3 branches behind it are unreachable by default and not built
  in CI (dead until the cleanup follow-up deletes them).
- GPUI 0.3 API adaptations: removed the manual `IntoElement` impl for
  `DocumentElement` (blanket impl now covers `Element` types); `role()`
  call sites use stateful `.id(...)` divs; `ScrollHandle::max_offset()`
  `.height` -> `.y`; `on_scroll_wheel`/`ScrollWheelEvent` renamed to
  `on_scroll`/`ScrollEvent`; window startup moved into a spawned task
  (`cx.open_window` returns a `Task` in 0.3) with `move` captures and
  `AsyncApp` `quit`/`activate` via `cx.update(...)`; two
  `explicit_auto_deref` clippy errors in the accessibility branches fixed.
- Linux `libc`/`xattr` pin retired: GPUI 0.3 removed the
  `gpui_http_client -> zed-async-tar -> xattr` chain from `Cargo.lock`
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
  `6005b49` (AsyncApp startup calls on non-Windows) and `ca94fe8` (GPUI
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
  retire the `experiments/gpui-accessibility` pinned-Zed workspace.

## Post-merge resolution (main @ `42dac1c`, 2026-12-17)

`main` advanced 13 commits after the migration started (Home rebuild, release
packaging, storage preferences, Geist fonts). `origin/main` was merged into
`gpui-0.3-migration` and the conflicts resolved:

- `crates/ui-gpui/src/shell.rs`: kept main's `open_launcher` closure and
  profile loading, and re-applied the 0.3 startup changes (window `Task` +
  `cx.spawn(...).detach()`, `AsyncApp` `update` wrappers,
  `gpui_platform::application()`).
- `crates/ui-gpui/src/dispatch.rs`, `lib.rs`: kept main's `about_text()` helper
  and updated its GPUI version string to 0.3.0.
- `crates/ui-components/src/text_input.rs`: main's new right-click handler
  called the 0.2 `focus(window)`; updated to `focus(window, cx)`.
- `crates/platform-windows/src/visibility.rs`,
  `crates/platform-api/src/window/x11_native.rs`, `text_input.rs` bell
  comment: updated stale 0.2.2 claims in comments to the 0.3.0 behaviour.
- `docs/alpha/README.md`, `docs/framework-gate.md`: accepted main's deletion
  from the repository (files remain on disk, ignored).
- `README.md`, `CONTRIBUTING.md`: kept main's rewrite; bumped Rust 1.99.1 to
  1.100.1.
- `docs/build/dependency-inventory.md` / `.spdx.json`: regenerated from the
  merged lockfile (688 packages).

Commands re-run on Windows after resolution:

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | exit 0 |
| `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` | exit 0 |
| `cargo test --workspace --lib --bins --tests --locked --offline` | exit 0 |
| `cargo test --workspace --doc --locked --offline` | exit 0 |
| `cargo build -p ansa-desktop --locked --offline` | exit 0 |
| `target/debug/ansa-desktop.exe --smoke-test` | exit 0 (window created, two frame callbacks; opaque glass fallback on this host) |
| `target/debug/ansa-desktop.exe --interaction-smoke-test` | exit 0 — `102 synthetic widget/action stages passed` |
| `python scripts/dependencies/inventory.py --check` | exit 0 — `688 packages checked; 54 not observed for declared CI targets` |
| `python -m unittest discover -s scripts/dependencies/tests` | 31 tests OK |
| `python scripts/release/version.py --check` | exit 0 |
| `python -m unittest discover -s scripts/release/tests` | 10 tests OK |
| `python -m unittest discover -s scripts/build/tests` | 14 tests OK |
