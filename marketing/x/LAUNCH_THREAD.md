# X — launch thread

Account does not exist yet. Post from the account described in
[PROFILE.md](PROFILE.md). Every post below is under 280 characters of raw text;
the count in each heading is computed, not estimated. X counts a link as 23
characters, so posts with a URL have more usable room than the number suggests.
No emoji, no hashtags, no ask for reposts.

Paste the fenced block exactly. Do not add a "1/8" prefix; numbering in the
headings is for our reference only.

---

## 1/8 · 232 chars

```text
I built Ansa: a free, open-source keyboard launcher for Windows 11.

Ctrl+Space, type, Enter. Rust core, Rust GPUI interface, no webview, no account, no telemetry.

It is 0.1.0-alpha.1. Windows 11 x64 only.

github.com/ansalabs/ansa
```

---

## 2/8 · 277 chars

```text
The bet is that a launcher is a local tool.

Search, calculator, emoji lookup, clipboard history and snippets all run on your machine. No sign-in.

One outbound request exists: preview metadata for a link you copied. Public hosts, bounded, no credentials, no query text logged.
```

---

## 3/8 · 265 chars

```text
Search is deterministic, ranked in four tiers: exact, prefix, token, fuzzy.

There is a golden relevance corpus in the repo and a held-out top-1 of 0.897.

That is a number you can reproduce and argue with, which is the point. No comparative benchmarks are claimed.
```

---

## 4/8 · 253 chars

```text
The calculator is offline and typed. =12*(3+4), =10 km to mi.

Percentages, exponentiation, length/mass/time/temperature units. 256-character cap. Invalid input gives a typed error and cannot fall through to launching an app.

No shell evaluation, ever.
```

---

## 5/8 · 249 chars

```text
Emoji search is a licensed Unicode 16.0 set, 139 entries, copy mode.

Clipboard history is sealed with Windows DPAPI, which is user-bound: any process running as you can decrypt it. A lock on the drawer, not a safe.

Snippets and scripts stay local.
```

---

## 6/8 · 257 chars

```text
Scripts run with your privileges and are not sandboxed. That is stated in the README, in the limitations file and in the UI.

Window actions: move, resize, focus, close.

Keyboard only: arrows, Ctrl+K for the action panel, Escape closes one layer at a time.
```

---

## 7/8 · 254 chars

```text
What it does not do, so you can decide before installing:

No extensions. No MCP or agent execution. No file search. No cloud sync. No auto-update. No macOS or Linux build.

The binary is not signed, so SmartScreen may warn. Checksums are on the release.
```

---

## 8/8 · 178 chars

```text
It is Apache-2.0. The source is the argument:

github.com/ansalabs/ansa

If something breaks, the useful report is what you typed and what the status line said. I read all of it.
```

---

## Posting notes

- Attach `docs/alpha/screenshots/search/search-mixed.png` to post 1/8 and
  `docs/alpha/screenshots/collections/snippets-populated.png` to post 5/8.
- If X truncates a post because of a link card, move the URL into a reply rather
  than cutting a limitation from post 7/8.
- If a correction is needed, reply in the thread. Do not delete a post people have
  already quoted.
- Do not quote-tweet the thread from the same account to boost it.
