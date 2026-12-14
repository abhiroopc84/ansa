# FAQ

The answers as they should be given: first line direct, limits in the same
breath, no hedging. If an answer here and the code disagree, the code is right.

## Product

**What is Ansa?**
A free, open-source keyboard launcher for Windows 11. Press Ctrl+Space, type an
application name, a calculation, a snippet keyword or an emoji name, press Enter.

**What does it cost?**
Nothing. Apache-2.0, source at https://github.com/ansalabs/ansa.

**What version is this?**
`0.1.0-alpha.1`. Alpha. It is not a finished release and it is not described as
one anywhere in the repo.

**Which platforms?**
Windows 11 x64 is the only natively accepted platform. macOS and Linux adapters
exist in the source tree, are cross-compile checked, and have not passed native
acceptance — they are not supported and there is no build for them.

**Does it need an account?**
No account, no sign-in, no licence key.

**Does it use Electron or a webview?**
No. Rust core, Rust GPUI native interface. The renderer and the core are separate
crates.

## Privacy and network

**Does it send telemetry?**
No. No analytics, no crash reporting, no account, no sync.

**So what leaves the machine?**
One thing: when you copy or select a link, Ansa may make a single outbound HTTP(S)
request to fetch preview metadata for that link. Public hosts only, bounded sizes
and timeouts, no credentials sent, and query text is not logged. Everything else —
search, calculator, emoji lookup, clipboard history, snippets — is local.

**Is the clipboard encrypted?**
Clipboard history is sealed with Windows DPAPI. Be precise about what that means:
DPAPI is user-bound, not passphrase-protected. Any process running as your user
can decrypt it. `lock()` is a session gate, not cryptographic re-authentication.
There is no cross-user or cross-machine recovery.

**Is there a private mode?**
Yes. Clipboard capture can be paused, and there is a private mode. Both are
persisted. One honest caveat: after you resume, the current selection may be
captured.

**Where is my data?**
`%LOCALAPPDATA%\Ansa` — settings, quicklinks, snippets, scripts, clipboard history,
logs and diagnostics.

**Does uninstalling delete my data?**
No. Uninstall removes the program and leaves that folder, so a reinstall keeps
your settings. Delete the folder yourself for a clean start.

**Can I back it up?**
Backup and restore are verified at the storage layer, through the CLI and storage
APIs. There is no desktop settings screen for it yet.

## Safety

**Do scripts run sandboxed?**
No. Scripts are stored locally and run with your privileges. That is a stated
boundary, not a bug. If you would not run it in a terminal, do not put it in Ansa.

**Can the calculator run shell commands?**
No. It parses numbers, unary signs, `+ - * /`, postfix `%`, right-associative `^`,
parentheses and a bounded unit catalogue for length, mass, time and temperature.
256-character input cap, 32 nesting levels, no shell evaluation. Invalid
arithmetic shows a typed error and cannot fall through to launching an app.

**Why does Windows warn me when I install?**
The binary is not code-signed, so SmartScreen may show a warning on first run.
There is no certificate and therefore no "trusted publisher" name. Choose "More
info" then "Run anyway" if you have decided you trust the build, or build it from
source instead. The warning is expected, not a symptom of a modified download —
verify the SHA256 checksum on the release page.

**Is it audited?**
No third-party security audit has been performed. The source is readable Rust and
that is the claim: auditable, not audited.

**Is it accessible?**
Unverified. No screen-reader acceptance run, no keyboard-only regression sweep, no
UIA/AccessKit parity claim. Keyboard-only navigation is implemented throughout
(arrows, Ctrl+K action panel, Tab, layered Escape), but that is not the same thing
as screen-reader support and it is not claimed as such.

**Does it retry failed actions?**
No. Actions are typed and go through a registry; consequential ones require
explicit confirmation, and an uncertain effect is reported as `Denied` or
`Unverified` rather than retried. A window switch that Windows refused is not
reported as success.

## Features

**Can it search files?**
No. File search is not implemented.

**Extensions? Integrations? MCP? Agents?**
None. There is no extension runtime and no MCP or agent execution.

**Does it sync across machines?**
No. There is no cloud path.

**Does it replace my Start menu search?**
It launches classic and packaged Windows applications, with launch-or-switch.
Packaged (MSIX) apps are launched but cannot be switched to an existing window —
that is reported as a launch, not a switch. Classic switching is best-effort:
Windows can deny activation and the result says so.

**Can I bind a different key?**
Ctrl+Space is the global summon, registered through `RegisterHotKey`. If another
application owns it, Ansa reports the conflict instead of taking the shortcut
silently. The alpha does not offer a shortcut picker.

**Does it auto-update?**
No. Download the next release yourself.

**Does it support light mode?**
Yes — Oxocarbon light and dark palettes, Ctrl+Shift+T, dark by default. Glass
backdrop toggles on Ctrl+Shift+G. If the compositor or transparency settings do
not allow it, Ansa reports `Glass: Unavailable` and stays opaque.

**How good is the search, really?**
Deterministic, four tiers: exact, prefix, token, fuzzy. There is a golden
relevance corpus in the repository and a held-out top-1 of 0.897. That is a
number you can reproduce and argue with, which is the point. There are no
comparative benchmarks against other launchers and none are claimed.

**Is it ready for my whole team?**
It is an alpha, unsigned, per-user and Windows 11 x64 only. Deploying it to a
managed fleet is not a supported use.

## Contributing

**How do I report a bug?**
https://github.com/ansalabs/ansa/issues/new/choose — include the version, what you
typed, what happened, and whether the status line showed an error.

**Can I contribute?**
Yes, Apache-2.0. Read the alpha scope in `docs/alpha/` first: the open gates are
accessibility acceptance, human dogfooding, installer acceptance and release
signing, in roughly that order.

**Is there a Discord?**
Not yet. Until there is, GitHub issues are the support channel.
