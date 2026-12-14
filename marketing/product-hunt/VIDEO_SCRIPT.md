# Product Hunt — demo video script

Target 45-60 seconds, no voiceover required (captions carry it), 1080p or better,
recorded from the running application. Nothing staged: if a step fails on camera,
keep the failure — the status line saying `Denied` is more on-brand than a retry.

Rules: no cursor flourishes, no zoom-punch transitions, no music with a beat drop,
no text claiming a feature that is not on screen.

---

## Scene 1 — Cold open (0:00-0:04)

**Picture:** the launcher appearing over a normal desktop. Frameless dark glass,
no title bar. Nothing typed yet: active runs, favourites, suggestions, first-use
commands.

**Caption:** `Ctrl+Space`

**Voice (optional):** "One key, over whatever you're doing."

---

## Scene 2 — Search (0:04-0:12)

**Picture:** type a few characters. Results narrow through tiers — exact, then
prefix, then token, then fuzzy — visible as reordering rather than a spinner.

**Source:** screen recording; still available at
`docs/alpha/screenshots/search/search-mixed.png`

**Caption:** `deterministic ranking — exact, prefix, token, fuzzy`

**Voice:** "Search is deterministic, ranked in four tiers. No network call, no
spinner."

---

## Scene 3 — Act, then admit the outcome (0:12-0:20)

**Picture:** arrow to an application, Enter. Then a second attempt on a packaged
app, where the status line reports a launch rather than a switch.

**Caption:** `packaged apps launch; switching to them is not implemented`

**Voice:** "Classic apps launch or switch. Packaged apps launch — switching to a
packaged window isn't implemented, and the status line says so."

---

## Scene 4 — Calculator (0:20-0:28)

**Picture:** type `=10 km to mi`, then `=12*(3+4)`. Then type something invalid and
show the typed error staying in the calculator instead of falling through to an
app launch.

**Caption:** `=10 km to mi` · `no shell evaluation`

**Voice:** "Arithmetic is offline and typed. Units and constants need the leading
equals. Invalid input errors; it never becomes a shell call."

---

## Scene 5 — Snippets and scripts (0:28-0:38)

**Picture:** the snippets list, then the scripts list.

**Source:** `docs/alpha/screenshots/collections/snippets-populated.png`,
`docs/alpha/screenshots/collections/scripts-populated.png`

**Caption:** `local storage` · `scripts run with your privileges, unsandboxed`

**Voice:** "Snippets and scripts stay on disk. Scripts run with your privileges.
They are not sandboxed — that's stated, not implied."

---

## Scene 6 — Clipboard history (0:38-0:46)

**Picture:** clipboard history with pause and private mode visible.

**Source:** `docs/alpha/screenshots/linux-wsl/04-clipboard-history.png` — this
capture came from a Linux/WSL session and shows the clipboard surface, not the
Windows DPAPI path. Either re-capture it on Windows for the video, or caption it
as "clipboard history, local only" without naming the seal.

**Caption:** `sealed with Windows DPAPI — user-bound, not a passphrase`

**Voice:** "Clipboard history is sealed with DPAPI. Any process running as you can
decrypt it. It's a lock on the drawer, not a safe."

---

## Scene 7 — Window actions (0:46-0:52)

**Picture:** the window-actions surface: move, resize, focus, close.

**Source:** `docs/alpha/screenshots/window-management/window-actions.png`

**Caption:** `move · resize · focus · close`

---

## Scene 8 — Close (0:52-0:58)

**Picture:** the launcher dismissed with Escape back to the desktop. Then a plain
card: name, tagline, repo URL.

**Caption:**
```
Ansa — 0.1.0-alpha.1
A little less friction. A little more flow.
Windows 11 x64 · free · Apache-2.0 · unsigned, SmartScreen may warn
github.com/ansalabs/ansa
```

**Voice:** "Free, open source, alpha. Windows 11 only. The binary isn't signed, so
SmartScreen will warn you. Source's in the repo."

---

## Production notes

- Record at 60fps only if the source is genuinely smooth; otherwise 30fps, no
  frame interpolation.
- Cursor visible, no click ripples, no synthetic keystroke overlay that implies
  keys were pressed when they were not.
- Captions in the app's own type (Geist) at a legible size; body text must not be
  smaller than the smallest text in the capture.
- Total voice track under 130 words. If it runs long, cut scene 7, not the
  limitations.
- Export two cuts: 16:9 for PH/YouTube, 1:1 crop for X. Same audio, same captions.
