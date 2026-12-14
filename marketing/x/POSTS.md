# X — standalone posts

Account does not exist yet. One per day at most, mapped to
[CONTENT_CALENDAR.md](../CONTENT_CALENDAR.md). Each post is under 280 characters
of raw text and states one thing that is true today. No hashtags, no engagement
bait, no "repost if".

Paste the fenced block exactly.

---

## D0 · Ship post · 252 chars

```text
Ansa 0.1.0-alpha.1 is out: a free, open-source keyboard launcher for Windows 11.

Rust + GPUI, no webview, no account, no telemetry. Ctrl+Space, type, Enter.

Alpha, unsigned, Windows only. All of that is in the release notes.

github.com/ansalabs/ansa
```

---

## D1 · Product Hunt day · 259 chars

```text
The Ansa listing is up on Product Hunt today.

If you want the short version before clicking: Windows 11 only, alpha, unsigned binary, no extensions, no file search, no sync. One summon key and a local calculator that does units.

Details in the thread below.
```

---

## D2 · Why no webview · 274 chars

```text
Why no webview:

A launcher has to appear over whatever you are doing, immediately. A native GPUI window over a separable Rust core means search and calculator logic can be tested without a renderer at all.

The cost: GPUI is young and its accessibility story is unfinished.
```

---

## D3 · Calculator scope · 259 chars

```text
The calculator refuses more than it does.

Currencies, dates, time zones and natural language are unsupported by design. =10 km to mi works. "how many dollars is 20 euros" is a search, not an arithmetic guess.

Typed errors instead of confident wrong answers.
```

---

## D4 · Clipboard honesty · 252 chars

```text
Clipboard history, honestly:

It is sealed with Windows DPAPI, which is user-bound, so any process running as your user can decrypt it. lock() is a session gate, not re-authentication.

Pause and private mode exist. "Encrypted" would be the wrong word.
```

---

## D5 · Window modes · 264 chars

```text
Two window modes: Compact and Expanded.

Compact is a genuinely shorter native window with the search header anchored. Expanded gives the list room. It expands automatically when you type, open the action panel or switch views.

Native resize, not a rendered fake.
```

---

## D6 · Alpha costs · 263 chars

```text
The part I would want to know before installing an alpha:

No auto-update. The binary is not code-signed, so SmartScreen may warn. No crash reporting, so if it dies quietly I will not hear about it.

Issues are the support channel. github.com/ansalabs/ansa/issues
```

---

## D7 · Week-one follow-up · 198 chars

```text
Week one of the Ansa alpha: the reports that came in, what got fixed, what is still open.

No install numbers, because there is no telemetry and I am not going to invent them.

Write-up in the repo.
```

---

## D10 · Ranking · 268 chars

```text
How the ranking works, briefly:

Exact, prefix, token, fuzzy, in that order, deterministically. Ties resolve on stable identity, not on a model.

The golden corpus and the held-out split are both in the tree. If a specific ordering is wrong, you can point at the case.
```

---

## D14 · Dogfooding status · 272 chars

```text
Two weeks in, and the honest state of dogfooding:

There is still no two-week daily-use evidence in the repo. Real use surfaces keyboard, focus and summon regressions that synthetic tests do not.

So the limitations file still says so. It changes when the evidence exists.
```

---

## D18 · Windows specifics · 273 chars

```text
Windows-specific thing worth knowing:

Ansa finds classic and packaged (MSIX/AUMID) apps. Classic apps launch or switch. Packaged apps launch, but switching to an existing packaged window is not implemented, so it reports a launch.

Denied and Unverified are real outcomes.
```

---

## D20 · What leaves the device · 269 chars

```text
What Ansa sends off your machine:

One HTTP(S) request, only when you copy or select a link, to fetch preview metadata. Public hosts, bounded sizes and timeouts, no credentials, no query text in logs.

No account, no analytics, no crash reports. That is the whole list.
```

---

## Any day · Correction slot · 202 chars

```text
Correction: an earlier post said <X>. The accurate version is <Y>.

The source is docs/alpha/known-limitations.md. I would rather fix the post than leave a claim standing that the code does not support.
```

---

## Rules for this account

- One post a day maximum, and only when there is something factual to say.
- Screenshots must come from the cleared set in
  [assets/README.md](../assets/README.md). No mockups, no annotated mockups.
- Never post a number that is not in the repository.
- Never ask for reposts, likes or "a quick boost". Not once, not jokingly.
- If a reply corrects you and it is right, say so in a reply. If the original was
  widely quoted, post the correction instead of editing silently.
