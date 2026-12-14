# YouTube demo script

Channel does not exist yet. Only record this if there is time to record it
properly from the real application; a hurried video is worse than none, because
every frame is a claim.

Length: 2:30-3:00. Spoken, 16:9, no music bed above -20 LUFS, captions burned in
for the first 30 seconds and available as a track after that.

Do not show: an extension manager, a file search result, a sync screen, a settings
page with options that do not exist, a signed-publisher dialog, or an update
prompt. None of those surfaces exist.

---

## 0:00-0:15 — What this is

**Picture:** desktop, then the launcher appearing over it. Frameless, dark glass,
no title bar.

**On screen:** `Ansa 0.1.0-alpha.1` · `Windows 11 x64` · `alpha`

**Narration:**
"This is Ansa, a keyboard launcher for Windows 11. It is free, open source and in
alpha. This video shows what it actually does, including the parts that do not
work yet."

---

## 0:15-0:50 — Search and launch

**Picture:** press Ctrl+Space, type four or five characters. Results narrow. Move
with arrows. Enter launches. Then press Ctrl+Space again and show the empty-box
home: active runs, favourites, suggestions, first-use commands.

**On screen:** `exact → prefix → token → fuzzy`

**Narration:**
"Ctrl+Space summons it over whatever you are doing. Typing filters through four
tiers: exact matches first, then prefixes, then tokens, then fuzzy matches.
Deterministic — the same query gives the same order. Enter launches. With nothing
typed you get active runs, your favourites in the order you set, local suggestions
and a few first-use commands."

---

## 0:50-1:20 — Calculator

**Picture:** `=12*(3+4)`, then `=10 km to mi`, then an invalid expression that
produces a typed error and stays in the calculator.

**On screen:** `offline` · `no shell evaluation`

**Narration:**
"The calculator runs offline. Percentages, exponentiation, parentheses, and units
for length, mass, time and temperature. Units and constants need the leading
equals. If the input is invalid you get a typed error and it stays a calculation —
it never falls through to launching something or evaluating a shell command.
Currencies, dates and time zones are not supported, and it does not guess at
natural language."

---

## 1:20-1:50 — Snippets, scripts, clipboard

**Picture:** snippets list, scripts list, then clipboard history.

**Sources:** `docs/alpha/screenshots/collections/snippets-populated.png`,
`docs/alpha/screenshots/collections/scripts-populated.png`,
`docs/alpha/screenshots/linux-wsl/04-clipboard-history.png`

**On screen:** `scripts are not sandboxed` · `DPAPI is user-bound`

**Narration:**
"Snippets and scripts are stored locally. Scripts run with your privileges and are
not sandboxed — that is a boundary I state rather than hide. Clipboard history is
sealed with Windows DPAPI, which is user-bound, so any process running as you can
decrypt it. There is a pause and a private mode."

---

## 1:50-2:15 — Windows

**Picture:** window actions: move, resize, focus, close.

**Source:** `docs/alpha/screenshots/window-management/window-actions.png`

**On screen:** `move · resize · focus · close` · `Denied / Unverified are real outcomes`

**Narration:**
"Window actions move, resize, focus and close other windows. When Windows refuses
to hand over focus, the result says denied or unverified. It does not retry an
uncertain action, and it does not report success it cannot observe."

---

## 2:15-2:45 — The limits

**Picture:** the launcher dismissed, then a plain card. No stock footage.

**On screen:**
```
no extensions · no file search · no sync · no auto-update
unsigned binary — SmartScreen may warn
no screen-reader acceptance run
Windows 11 x64 only
```

**Narration:**
"What it does not have: no extension runtime, no file search, no cloud sync, no
auto-update. The binary is not code-signed, so Windows will warn when you install
it. macOS and Linux adapters exist in the source tree but they are not supported.
There has been no screen-reader acceptance run, so I am not claiming accessibility
support. It is an alpha."

---

## 2:45-3:00 — Close

**Picture:** the launcher over the desktop one more time, dismissed with Escape.
Then a static card.

**On screen:**
```
Ansa
A little less friction. A little more flow.
Free · Apache-2.0 · Windows 11 x64
github.com/ansalabs/ansa
```

**Narration:**
"Free, Apache-2.0, Windows 11 only. Source and the full limitations list are in the
repository. If something breaks, tell me what you typed and what the status line
said."

---

## Description text

```
Ansa is a free, open-source, local-first keyboard launcher for Windows 11.
0.1.0-alpha.1. Rust core, Rust GPUI interface, no webview, no account, no
telemetry.

Documented limits: no extensions, no file search, no cloud sync, no auto-update,
no macOS or Linux support, unsigned binary, no screen-reader acceptance run.

Source: https://github.com/ansalabs/ansa
Limitations: https://github.com/ansalabs/ansa/blob/main/docs/alpha/known-limitations.md

Chapters
0:00 What this is
0:15 Search and launch
0:50 Calculator
1:20 Snippets, scripts, clipboard
1:50 Window actions
2:15 The limits
2:45 Where to get it
```

## Production checklist

- [ ] Recorded on Windows 11 x64, at 1080p or 1440p, 30 or 60fps.
- [ ] One take per section; no jump cuts that hide a failed step.
- [ ] Any failure that happens on camera stays in, or the section is re-recorded
      and the failure is mentioned in the narration.
- [ ] No text overlay claims a feature that is not visible in that shot.
- [ ] Every screenshot used is from the cleared set.
- [ ] Narration reviewed against [../BRAND_GUIDELINES.md](../BRAND_GUIDELINES.md)
      for banned words.
