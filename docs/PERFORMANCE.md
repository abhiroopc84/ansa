# Performance

Measured, on one machine, with the shipped `0.1.0-alpha.1` release build. These
are the numbers this project can defend. Anything not listed here has not been
measured, and nothing here is a comparison with another launcher.

- [Test environment](#test-environment)
- [Method](#method)
- [Startup](#startup)
- [Idle cost](#idle-cost)
- [Size](#size)
- [Search and ranking latency](#search-and-ranking-latency)
- [Test suite](#test-suite)
- [What these numbers do not cover](#what-these-numbers-do-not-cover)
- [Known limitations](#known-limitations)
- [How to reproduce](#how-to-reproduce)

## Test environment

| | |
|---|---|
| Machine | ASUS TUF Dash F15 FX517ZC (laptop) |
| CPU | 12th Gen Intel Core i5-12450H, 8 cores / 12 threads |
| RAM | 15.6 GB |
| GPU | Intel UHD Graphics, driver 31.0.101.3962 (integrated) |
| OS | Windows 11 Home Single Language, 10.0.26300 |
| Display | Laptop panel, 125% scaling |
| Power | Laptop power plan, on AC |
| Toolchain | rustc 1.99.1 (58cf8f9c3 2026-10-13), `--release` (thin LTO, 1 CGU) |
| Data | Pre-existing profile in `%LOCALAPPDATA%\Ansa\alpha` except where noted |

An integrated GPU and a laptop CPU are the *lower* end of what a launcher should
run on, which makes them a reasonable target rather than a flattering one.

## Method

| Metric | How it was taken |
|---|---|
| Cold start | `Start-Process ansa-desktop.exe --smoke-test` timed with a `Stopwatch`, three consecutive runs. The smoke path creates the window, waits for two real frame callbacks and exits, so this is process start → first presented frames, not a claim about every GPU. |
| Idle memory | The launcher started normally, left untouched for 8 s, then `WorkingSet64` and `PrivateMemorySize64` read from the process object; a second reading 2 s later confirms it is not still climbing. |
| Idle CPU | `TotalProcessorTime` delta over a 10 s window with no input. |
| Search latency | `cargo run --release -p ansa-search --example index_bench -- --assert-p95-us 50000`: 10,000-command synthetic corpus, 50 warmup + 500 measured queries. |
| Provider latency | `cargo run --release -p ansa-alpha --example provider_bench -- --assert-p95-us 50000`: same corpus, through `set_query` + provider merge + engine batch reconciliation, i.e. the shell path rather than the index alone. |
| Size | `Get-Item`/`du` on the artifacts produced by `scripts/release/package.ps1`. |

Both benchmarks are asserted in CI, so a regression fails a build rather than
passing silently.

## Startup

`--smoke-test`, three runs, fresh process each time:

| Run | Wall time |
|---|---|
| 1 | 1,106 ms |
| 2 | 1,021 ms |
| 3 | 2,061 ms |

The spread is dominated by first-touch disk work on a laptop drive and by
Windows Defender scanning the freshly written 15 MB binary; run 3 came right
after a build. Treat **~1.0–1.2 s for a warm, previously-run binary** as the
representative figure and 2 s as the bad case.

What this includes: process creation, DirectComposition/backdrop setup, GPUI
initialisation, catalog load from cache, and the first two presented frames.
What it does not include: a full cold-boot state (nothing in the page cache),
which has not been measured, or summon latency after the process is already
running (see below).

**Summon on an already-running instance is not in this table.** The window is
hidden and re-shown by the global hotkey; that path has not been instrumented, so
there is no number to publish. Measuring it requires a physical hotkey press and
a frame-timing hook, which is on the dogfood list rather than this table.

## Idle cost

| Metric | Value |
|---|---|
| Working set (8 s after start) | 60.5–61.2 MB |
| Working set (+2 s) | 60.9–64.9 MB |
| Private bytes | 71.8–71.9 MB |
| Threads | 41–42 |
| Idle CPU | 3.4% of one core → 0.29% of 12 logical cores, over 10 s |

Idle cost is flat between the two readings: no growth was observed in a 10 s
window. A long-session (hours) leak check has **not** been done; that is an open
item rather than a "no leak" claim. The clipboard listener polls with a 700 ms
fallback only while the launcher runs, which is the main periodic cost.

## Size

| Artifact | Bytes | Human |
|---|---|---|
| `ansa-desktop.exe` (release) | 15,623,680 | 14.9 MiB |
| Installed / staged directory | 15,653,221 | 14.9 MiB |
| `ANSA-0.1.0-alpha.1-x64-portable.zip` | 6,701,745 | 6.39 MiB |
| `ANSA-Setup-0.1.0-alpha.1-x64.exe` | 6,555,877 | 6.25 MiB |
| `ANSA-0.1.0-alpha.1-sbom.spdx.json` | 1,464,148 | 1.40 MiB |

The executable is large for a launcher because GPUI links a full 2D/3D renderer
(blade, lyon, resvg, cosmic-text and friends) and the project builds with thin
LTO and one codegen unit for runtime speed. LZMA2 in the installer gets the
download to 6.25 MiB. Stripping debug info and switching to `opt-level = "s"`
were not attempted; the release profile is tuned for responsiveness, and no size
work has been done yet.

## Search and ranking latency

Release build, 10,000-command synthetic corpus. Microseconds:

| Path | p50 | p95 | p99 |
|---|---|---|---|
| Index ranking (`index_bench`) | 2,294 | 2,634 | 2,916 |
| `set_query` + providers + engine batch (`provider_bench`) | 2,892 | 9,345 | 9,830 |

CI asserts p95 < 50,000 µs (50 ms) for both, which is the Phase 1 exit criterion
and a deliberately loose ceiling. The provider path's p95 is roughly 3× the index
path because it also merges feature providers, clones commands, de-duplicates and
reconciles selection; it is still under 10 ms on this machine.

**These are query and ranking costs.** They exclude rendering, physical key
events and display latency, and the provider number was taken immediately after
a release rebuild, so treat it as an upper bound rather than a steady state.

## Test suite

`cargo test --workspace --lib --bins --tests --locked --offline`:

- 40 test binaries (crate libraries plus integration tests)
- **976 passed, 0 failed, 9 ignored**, 1 m 12 s wall time on a warm build. The
  ignored tests are the documented native-desktop ones, not skipped work.
- The suite covers search tiers and golden corpora, storage migrations and
  backup, vault sealing and tamper cases, clipboard filtering and store locks,
  script cancellation, registry authorization, coordinator deadlines, quicklink
  policy, calculator grammar, emoji grapheme integrity, and the UI's text model.

The exact commands and full record for this build are in
[VALIDATION.md](VALIDATION.md).

## What these numbers do not cover

- **End-to-end input-to-pixel latency.** Nothing here measures a keystroke
  reaching the screen; the synthetic interaction test proves the journey, not the
  frame timing.
- **Cold boot / first ever launch**, with nothing in the page cache.
- **Summon latency** on an already-running instance (hotkey → visible window).
- **Long sessions.** No multi-hour memory or handle-leak measurement.
- **Other hardware.** One laptop, one integrated GPU, one Windows build. No
  high-refresh display, no discrete GPU, no VM, no RDP.
- **Antivirus overhead** beyond the incidental cold-start spread above.
- **Comparison with any other launcher.** None was run, so no relative claim is
  made.

## Known limitations

- The 10k corpus is synthetic and evenly shaped; real Start Menus are smaller
  (156 entries on this machine) but have messier titles.
- The idle numbers include the profile's existing clipboard history; a large
  history would change them and has not been measured.
- Persisted ranking signals are not yet written by the desktop alpha, so no
  "warm ranking after a week" effect exists to measure.

## How to reproduce

```powershell
cargo build --release --locked -p ansa-desktop
cargo run --release --locked -p ansa-search --example index_bench -- --assert-p95-us 50000
cargo run --release --locked -p ansa-alpha --example provider_bench -- --assert-p95-us 50000

# startup + memory
$exe = "target\release\ansa-desktop.exe"
$sw = [Diagnostics.Stopwatch]::StartNew()
Start-Process $exe -ArgumentList '--smoke-test' -Wait
$sw.Elapsed.TotalMilliseconds

$p = Start-Process $exe -PassThru
Start-Sleep 8; $p.Refresh()
"$([math]::Round($p.WorkingSet64/1MB,1)) MB working set"
Stop-Process -Id $p.Id
```

Report the hardware alongside any number you publish; these figures are only
meaningful with their environment attached.
