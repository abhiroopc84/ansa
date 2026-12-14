# Product positioning

## One-liner

> Ansa is a free, open-source, local-first keyboard launcher for Windows.

## At four lengths

**Six words.** A local-first keyboard launcher for Windows.

**One sentence (35 words).** Ansa is a free, open-source keyboard launcher for
Windows 11, written in Rust with a native GPUI interface. Press Ctrl+Space, type,
press Enter. Search runs locally, there is no account, no webview and no telemetry.

**One paragraph (93 words).** Ansa is a keyboard launcher for Windows 11 that
opens over whatever you are doing when you press Ctrl+Space. Type an application
name and it launches or switches to it; type `=10 km to mi` and it converts;
type a snippet keyword and it copies the text. Search is deterministic and runs
on your machine, ranked through exact, prefix, token and fuzzy tiers. The
interface is native GPUI, not a webview, and the core is Rust you can read. It
is free, Apache-2.0, signed into no account, and it does not send telemetry.

**Long form.** See [PRODUCT_POSITIONING long copy](#long-copy) below and
[FAQ.md](FAQ.md).

## Positioning statement

For Windows 11 users who reach for the mouse too often and do not want another
account, Ansa is a keyboard launcher whose search, calculator, clipboard history
and snippets all run on the local machine. Unlike launchers built on a web
runtime or tied to a hosted account, Ansa ships a Rust core with a native GPUI
interface, has no extension runtime to sandbox, and makes no network call except
one outbound HTTP(S) request to fetch preview metadata for a copied or selected
link.

## Who this is for

- Windows 11 x64 users who already work keyboard-first and want a summon key that
  is not bound to a browser or an IDE.
- People who will read the source of a tool that can run their scripts.
- People on machines where a webview-based launcher is unwelcome, slow to start,
  or against policy.
- Developers who want a launcher whose ranking behaviour they can point at and
  argue with, because the relevance corpus is in the repository.

## Who this is not for

- macOS and Linux users. Adapters exist in the tree, but they are not accepted
  and not supported. Do not tell anyone otherwise, even in a reply.
- Anyone who needs extensions, integrations, MCP tools or agent execution. None
  of that exists.
- Anyone who needs file search. It is not implemented.
- Anyone who needs multi-device sync. There is no cloud path at all.
- Anyone who needs an accessibility guarantee today. No screen-reader acceptance
  run has been performed.
- Anyone deploying to a managed fleet. The installer is per-user and unsigned.

## The three pillars

**1. Local by construction, not by policy.**
Search, the calculator, emoji lookup, clipboard history and snippets are local.
Clipboard history is sealed with Windows DPAPI. There is no account, no analytics
and no crash reporting. The only outbound traffic is a single HTTP(S) request to
fetch preview metadata for a copied or selected link, restricted to public hosts
with bounded sizes and timeouts, no credentials and no query text logged. That is
a smaller surface than "we don't sell your data", and it is checkable.

**2. Native, not embedded.**
Rust core, Rust GPUI interface, no webview. The window is frameless with a native
Windows 11 glass backdrop, Oxocarbon palettes and bundled Geist type. The renderer
and the core are separable crates, so the search and calculator logic can be
tested without a UI.

**3. Explicit about outcomes.**
Actions go through a typed command/action registry. Consequential actions require
confirmation. Uncertain effects are never retried automatically — the launcher
reports `Denied` or `Unverified` rather than claiming success, including on
application switch, where Windows can refuse activation. The status line tells you
what happened, not what was supposed to happen.

## Proof points

Each of these is implemented and described in `README.md`. Use the wording as
written; do not upgrade it.

| Claim | Evidence in the product |
| --- | --- |
| Deterministic search with tiers | Exact/prefix/token/fuzzy ranking, golden relevance corpus, held-out top-1 0.897 |
| Results stay responsive | Virtualized results list |
| Nothing on an empty box | Zero-query home with active runs, ordered favourites, local suggestions, first-use commands |
| Two window sizes | Compact and Expanded modes with native resize |
| Favourites that survive | Persistent favourites with in-place reorder and aliases |
| Actions that admit failure | Typed registry, explicit confirmation, no automatic retry of uncertain effects |
| Windows app coverage | Classic and packaged (MSIX/AUMID) discovery, launch-or-switch; packaged switch unsupported and reported as a launch |
| Calculator you can trust offline | Percentages, exponentiation, length/mass/time/temperature units, typed errors, no shell evaluation |
| Emoji without a web call | Licensed Unicode 16.0 set, 139 entries, copy mode |
| Clipboard with a seal | DPAPI-sealed history, pause and private mode, local-only link previews |
| Scripts are code | Stored locally, run with your privileges, explicitly not sandboxed |
| Window control | Move, resize, focus, close |
| First run that explains itself | Onboarding with recoverable shortcut-conflict reporting |
| One summon key | Ctrl+Space, with registration errors shown explicitly |
| A look that is not a web app | Oxocarbon light/dark, Geist, native glass backdrop on Windows 11 |
| Keyboard only | Arrows, Ctrl+K action panel, Tab, layered Escape |

## What we deliberately do not claim

No extension runtime. No MCP or agent execution. No file search. No cloud sync.
No telemetry. No screen-reader acceptance run. No performance parity benchmarks.
No Raycast compatibility. No two-week dogfooding evidence. No code signing, so no
"trusted publisher" and no SmartScreen-free install. No auto-update.

## Long copy

Ansa exists because a launcher is the wrong place to require a web runtime and an
account. The tasks a launcher does — find an app, do a calculation, paste a
snippet, fetch a link you copied — are local tasks. Ansa does them locally, in
Rust, behind a single Ctrl+Space.

The search is deterministic and tiered: exact matches, then prefixes, then tokens,
then fuzzy. There is a golden corpus in the tree and a held-out top-1 of 0.897, so
the ranking is a thing you can inspect and disagree with rather than a black box.
The results list is virtualized. With nothing typed you get a home surface: active
runs, your ordered favourites, local suggestions and a short set of first-use
commands.

Everything that touches another program is explicit. Actions are typed and go
through a registry that requires confirmation for consequential ones. When the
outcome is uncertain — a window switch Windows refused, a paste the destination
never confirmed — Ansa says so instead of reporting success. Scripts run with your
privileges and are not sandboxed; that is a deliberate, stated boundary, not an
oversight.

The interface is a native GPUI window, frameless, with Oxocarbon palettes and Geist
type, and on Windows 11 a real compositor glass backdrop rather than a blurred
screenshot. It is a Windows 11 x64 alpha. macOS and Linux adapters exist in the
tree and are not supported. The binary is not signed, so SmartScreen may warn. It
is Apache-2.0 and free, and if you want to know exactly what it does, the source
is the answer.
