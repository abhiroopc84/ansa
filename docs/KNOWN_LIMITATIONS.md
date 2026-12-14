# Known limitations

What this build does not do, does not do well, or has not verified. This page is
user-facing and deliberately blunt: if something here affects you, you should know
before you install. The engineering-level record, with test evidence, is
[alpha/known-limitations.md](alpha/known-limitations.md).

Version: `0.1.0-alpha.1`. Platform: Windows 11 x64.

## Platform support

| Limitation | Impact |
|---|---|
| **Windows 11 x64 only.** | Windows 10 is untested. Windows 11 ARM64 runs the x64 build under emulation and is untested. |
| **macOS and Linux are not supported.** | Adapters exist and are compile-checked; no native acceptance run has happened and there is no download. |
| **No packaging (MSIX) app switching.** | Packaged apps are found and launched by AUMID, but Ansa cannot match one to a running window, so it reports `Launched` instead of `Switched`. |
| **Classic app switching is best effort.** | Windows may deny activation. Ansa reports `Denied` or `Unverified`; it never claims a switch it did not observe. |
| **No ARM64 native build.** | See above; emulation only. |

## Installation and updates

| Limitation | Impact |
|---|---|
| **Unsigned binaries.** | SmartScreen warns on first run. There is no certificate and no reputation. |
| **No auto-update.** | Ansa never checks for a new version. You download releases yourself. |
| **No repair install.** | Reinstalling is the repair path. |
| **Upgrade path unverified on a clean machine.** | The installer definition supports in-place upgrade and preserves data; a second tester has not executed it. |
| **No package-manager distribution.** | No WinGet, Scoop, Chocolatey or Microsoft Store listing yet. |

## Accessibility

| Limitation | Impact |
|---|---|
| **No screen-reader acceptance run.** | There is no NVDA or Narrator evidence. UIA semantics exist for some controls and candidate-mode labels, but conformance is not claimed. |
| **Physical keyboard/IME testing is open.** | The keyboard journey is exercised synthetically. Real IME composition and physical key handling on unusual layouts are not verified. |
| **Focus order is designed, not audited.** | `Tab` reaches the footer and does not trap, but a full assistive-technology traversal has not been run. |

This is the largest open usability risk in the product.

## Keyboard and window

| Limitation | Impact |
|---|---|
| **Some shortcuts are reserved.** | If the desktop or another app owns a combination, use `Start Setup` to choose a different one. |
| **Theme and glass are session settings.** | `--light` / `--opaque` and the toggles apply to the process; they are not persisted. |
| **Mixed-DPI multi-monitor is a weak spot.** | Moving the window between differently scaled displays may keep the previous scale until it is re-shown. |
| **Frameless means no native window controls.** | `Escape` hides, `Ctrl+Q` quits, and the window cannot be dragged or resized by the title bar. |

## Features that are partial

| Limitation | Impact |
|---|---|
| **Quicklink authoring is CLI-only.** | Creating or editing a quicklink requires `ansa quicklink import` with Ansa closed. Templated links with unresolved arguments are hidden from the launcher rather than launched half-filled. |
| **Local-path quicklinks are not launchable from the desktop.** | Only resolved HTTP(S) targets with a `Browser`/`DefaultApp` opener are composed; local paths are previewable in the CLI. |
| **No quicklink argument-entry screen.** | A quicklink that needs an argument cannot be run from the launcher. |
| **Icon rendering is not wired.** | The platform can extract a 32×32 ICO, but result rows show text and metadata rather than application icons. |
| **Emoji: copy, then paste.** | `Enter` copies; Ansa does not verify an insertion. There is no full variant picker. |
| **Snippets expand nowhere else.** | A snippet keyword is searchable inside Ansa; typing it in another application does nothing. |
| **Snippet content is unencrypted.** | Plain text in the local database. Do not store secrets in a snippet. |
| **No script environment editor.** | Scripts carry a command and a working directory; there is no per-script environment or PATH editor. |
| **Scripts are not sandboxed.** | They run with your privileges. Cancellation covers the process tree unless a process deliberately escapes it. |
| **Window actions are Windows-first.** | macOS uses Accessibility and X11/Sway paths exist, but only Windows is accepted. Wayland depends on the compositor. |

## Clipboard history

| Limitation | Impact |
|---|---|
| **Capture only while Ansa runs.** | Closing the app stops history. |
| **Sealing is user-bound.** | DPAPI protects against other accounts and offline copies, not against a process running as you. `lock()` is a session gate. |
| **Sensitivity detection is heuristic.** | It is not proof; assume a secret can end up in history. |
| **No automatic paste of images or file lists.** | Text insertion is copy-first; images and file lists are copy-only. |
| **No cross-machine restore of sealed data.** | DPAPI-sealed items will not decrypt under another user or on another machine. |
| **Day groups and copied times are UTC.** | Local-time display is not implemented. |

## Search and ranking

| Limitation | Impact |
|---|---|
| **Ranking is deterministic, not semantic.** | No embeddings, no natural-language queries, no "did you mean". Held-out top-1 is 0.897 on the project's own corpus. |
| **Diacritics and transpositions are documented gaps.** | Some near-miss spellings will not match. |
| **Learning is local and session-scoped in the desktop alpha.** | Favourites persist; usage/recency signals are not yet written to storage, so rankings reset when the process exits. |
| **No file search.** | Only applications, commands, quicklinks, snippets, scripts, clipboard entries and windows are searchable. |
| **`ansa doctor` under-reports two capabilities.** | It prints `clipboard capture: unsupported` and `window control: unsupported` although the desktop provides both; the CLI capability probe is stale. Trust the launcher, not that line. |

## Calculator

| Limitation | Impact |
|---|---|
| **`f64`, not decimal finance arithmetic.** | `0.1+0.2` displays `0.3`; long money sums can drift. |
| **No currencies, dates, time zones or data sizes.** | `15% of 240` is rejected as natural language — write `240*15%`. |
| **No variables or history.** | Each expression stands alone. |

## Privacy and data

| Limitation | Impact |
|---|---|
| **Link preview makes a network request.** | To the host of the copied/selected link, under strict bounds. No per-site opt-out yet. DNS rebinding and a hostile origin remain residual risks. |
| **No backup UI.** | Backup/restore exists in the storage layer and the CLI demo, not as a settings screen. |
| **No crash-recovery drill.** | WAL and transactions are used, but a desktop crash/restart drill has not been recorded. |
| **`doctor` is not read-only.** | It opens and may migrate the database you point it at. |

## Reliability

| Limitation | Impact |
|---|---|
| **One instance per user session.** | A second launch is refused rather than joined; there is no "show existing window" IPC command. |
| **No crash reporting.** | A crash is silent. Logs in `%LOCALAPPDATA%\Ansa\alpha\logs` are the only evidence. |
| **Sleep/resume and session changes are lightly handled.** | The hotkey is re-registered and the window state is restored, but full lifecycle acceptance on hardware is open. |

## Claims this project does not make

- No benchmark or performance parity with other launchers. The numbers in
  [PERFORMANCE.md](PERFORMANCE.md) are query/ranking costs and startup timings on
  one machine, not a comparison.
- No accessibility conformance.
- No Raycast compatibility, extension compatibility or extension runtime.
- No two consecutive weeks of daily use.
- No security audit, no penetration test, no bug bounty.
- No guarantee that every reported regression has a disposition; regression
  reports from real use do not exist yet.
