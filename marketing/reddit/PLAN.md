# Reddit plan

Reddit is the channel most likely to remove the post and the one where removal
does the most damage, so it is planned last and gated hardest.

## Required step, before any post

For each subreddit, on the morning of the intended post:

- [ ] Read the sidebar **and** the wiki page on self-promotion, in full.
- [ ] Record below: the rule text, the date read, and the verdict.
- [ ] Check whether a flair is required for project/showcase posts.
- [ ] Check the account's age and karma against the subreddit's minimum.
- [ ] If the rules are ambiguous, message the moderators **before** posting and
      wait for an answer. "They probably won't mind" is how a post gets removed.
- [ ] Contribute real comments in that subreddit for a while before posting, if
      the rules expect participation. Launch week is not the time to start.

If any box cannot be ticked, skip the subreddit and note the skip. A skipped
subreddit costs nothing; a removed post costs the account's standing.

## Shortlist

Candidates only. None of these are confirmed to allow this post, and the rules
change.

| Subreddit | Why it fits | Rule check | Verdict |
| --- | --- | --- | --- |
| r/rust | Rust core, GPUI, relevance corpus, real engineering tradeoffs | Self-promo rules are strict; project posts usually need a technical write-up, not a launch announcement | Check. Likely needs a technical post, not this one. |
| r/Windows11 | Exact platform audience | Many subs restrict app promotion to a weekly thread or ban it outright | Check. If restricted, use the weekly thread only. |
| r/opensource | Apache-2.0, no telemetry, auditable | Often allows project posts with disclosure; some require a set format | Check. |
| r/software | General software audience | Self-promo is usually allowed with disclosure; low tolerance for marketing tone | Check. |
| r/SideProject | Built for this | Usually tolerant of launch posts; low technical depth in replies | Check. |
| r/coolgithubprojects | Repository-first posts | Format expects repo link in title | Check. |
| r/commandline | Keyboard-first audience | Tends to be strict about GUI apps and self-promo | Check. Probably skip: it is a GUI launcher. |

Do not post to more than two subreddits on the same day, and never the same text
twice.

## Draft A — r/software, r/SideProject

**Title**

```
I built a local-first keyboard launcher for Windows in Rust — no webview, no account, no telemetry
```

**Body**

```
I've been building Ansa, a keyboard launcher for Windows 11. It's free,
Apache-2.0, and the alpha is public today.

What it does: Ctrl+Space, type, Enter. Application search (classic shortcuts and
packaged MSIX apps), a calculator that works offline with units, emoji search, a
clipboard history, snippets and scripts, and window actions (move, resize, focus,
close).

What makes it different from the launchers you already have: the search is
deterministic and tiered (exact, prefix, token, fuzzy), the relevance corpus is in
the repo with a held-out top-1 of 0.897, and there's no webview — Rust core, Rust
GPUI interface. Actions go through a typed registry, so when an outcome is
uncertain it says "Denied" or "Unverified" instead of claiming success.

What it doesn't do, because this is an alpha and you should know before
installing: no extensions, no file search, no cloud sync, no auto-update. Windows
11 x64 only — the macOS and Linux adapters in the tree aren't supported. The
binary isn't code-signed, so SmartScreen will warn. No screen-reader acceptance run
yet.

Privacy, precisely: no account, no analytics, no crash reporting. The one outbound
request is preview metadata for a link you copied or selected — public hosts,
bounded, no credentials, no query text logged.

Repo and limitations file:
https://github.com/ansalabs/ansa
https://github.com/ansalabs/ansa/blob/main/docs/alpha/known-limitations.md

I'm the author. Happy to answer anything about the ranking or the GPUI choice, and
reproduction steps for anything that breaks are genuinely more useful to me than
praise.
```

## Draft B — r/rust (technical framing, only if the rules allow it)

**Title**

```
A keyboard launcher in Rust + GPUI: tiered search with a golden relevance corpus, and an action registry that reports uncertainty
```

**Body**

```
I've been building a Windows launcher in Rust with GPUI — no webview, no Electron.
The parts that might be interesting here are the search and the action layer,
neither of which needs the renderer.

Search: four tiers (exact, prefix, token, fuzzy) over stable command identities, so
ordering doesn't reshuffle between runs. There's a golden corpus in the repo and a
held-out top-1 of 0.897. I'm not presenting that as a benchmark — it's one number
on one corpus, and the corpus is there so you can disagree with specific cases.

Actions: a typed command/action registry with opaque references and kind
capabilities. Consequential actions require explicit confirmation, and an uncertain
effect is never retried — the result is Denied or Unverified, and the UI shows it.
Windows can refuse window activation, so "switched successfully" would be a lie
about half the time.

The core is split from the renderer into separate crates so search, calculator and
registry logic run under `cargo test` with no window. Calculator is a bounded
parser (256 chars, 32 nesting levels), no shell evaluation anywhere.

Alpha caveats, because they're load-bearing: Windows 11 x64 only, unsigned binary,
no auto-update, no extension runtime, no file search, and the accessibility story
is unfinished — GPUI's accessibility support is the open gate in the repo and I
haven't done a screen-reader run.

https://github.com/ansalabs/ansa

Disclosure: I'm the author.
```

## Tone rules for replies

- Say "I'm the author" in the post body, not in a comment after someone asks.
- Concede bugs immediately. "Yes, that's broken" is a complete sentence.
- Never argue about votes, removal or moderation in the thread. Take it to modmail.
- No link drops in other people's threads. If someone asks for a launcher
  recommendation, answer the question first and mention Ansa only if it fits.
- Do not delete a post that went badly. Reply once with what you learned and stop.
- One follow-up post maximum, and only with new information (a fixed bug, a
  corrected limitation).

## If a post is removed

1. Read the removal reason.
2. Reply to the mod message once, asking which rule applies if it is unclear.
3. Do not repost it in the same subreddit that week.
4. Record the outcome in the table above so it is not repeated next release.
