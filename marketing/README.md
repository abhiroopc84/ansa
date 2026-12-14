# Ansa launch kit

Working copy for the `0.1.0-alpha.1` public alpha of Ansa, a free, open-source,
local-first keyboard launcher for Windows.

Everything in this directory is either (a) ready-to-post copy, or (b) a plan for
a channel that does not exist yet. Nothing here may be published before the
release artifacts it links to exist.

## State of the launch

| Item | State |
| --- | --- |
| Repository (public) | https://github.com/ansalabs/ansa |
| Version | `0.1.0-alpha.1`, alpha |
| Installer | Per-user Windows installer, no admin rights, plus portable ZIP |
| Code signing | None. SmartScreen may warn on first run. |
| Auto-update | None |
| Support matrix | Windows 11 x64 only. macOS/Linux adapters exist, not accepted, not supported. |
| Project site | Planned at https://ansalabs.github.io/ansa/ once Pages is enabled. Not live. |
| Product Hunt listing | Does not exist. To create. |
| Discord | Does not exist. To create. |
| X / Bluesky / Mastodon | No accounts. To create. |
| Analytics | None. There is no telemetry, so download and retention numbers will only ever come from GitHub's own counters. |

## Files

- [BRAND_GUIDELINES.md](BRAND_GUIDELINES.md) — name, tagline, voice, banned words, visual rules.
- [PRODUCT_POSITIONING.md](PRODUCT_POSITIONING.md) — one-liners at four lengths, audience, proof points.
- [LAUNCH_PLAN.md](LAUNCH_PLAN.md) — phases, channel sequence, risk register, what we will not do.
- [LAUNCH_CHECKLIST.md](LAUNCH_CHECKLIST.md) — release-readiness gates before any copy goes out.
- [CONTENT_CALENDAR.md](CONTENT_CALENDAR.md) — 30 days, pre-launch to post-launch, action plus asset.
- [FAQ.md](FAQ.md) — the questions that will actually be asked, answered plainly.
- [product-hunt/](product-hunt/) — [submission](product-hunt/SUBMISSION.md), [founder comment](product-hunt/FOUNDER_COMMENT.md), [objections](product-hunt/OBJECTIONS.md), [launch-day checklist](product-hunt/LAUNCH_DAY_CHECKLIST.md), [video script](product-hunt/VIDEO_SCRIPT.md).
- [x/](x/) — [profile setup](x/PROFILE.md), [launch thread](x/LAUNCH_THREAD.md), [standalone posts](x/POSTS.md).
- [hacker-news/SHOW_HN.md](hacker-news/SHOW_HN.md) — Show HN title and text.
- [reddit/PLAN.md](reddit/PLAN.md) — subreddit shortlist and the rules check that gates every post.
- [linkedin/POSTS.md](linkedin/POSTS.md) — two posts for a professional audience.
- [peerlist/SUBMISSION.md](peerlist/SUBMISSION.md) — project launch fields.
- [youtube/SCRIPT.md](youtube/SCRIPT.md) — 2-3 minute demo narration.
- [directories/PLATFORM_MATRIX.md](directories/PLATFORM_MATRIX.md) — every channel, its status and its constraints.
- [assets/README.md](assets/README.md) — the screenshots cleared for use, with paths and alt text.

## Rules this kit is written to

1. **Only verified facts.** No invented metrics, download counts, testimonials,
   reviews, funding, team size, customers, benchmarks or URLs. If a number is
   not in `docs/alpha/` or the repository, it does not go in the copy.
2. **Alpha means alpha.** No production-readiness, security-guarantee or
   accessibility-conformance claim, in any phrasing.
3. **No parity claims.** Not with Raycast, not with Spotlight, not with anything.
   Ansa has no extension runtime, no MCP/agent execution, no file search, no
   cloud sync.
4. **No hype.** No "revolutionary", "game-changing", "world's first",
   "best-in-class", no fake urgency, no countdowns.
5. **No engagement manipulation.** No vote requests, no pods, no incentivised
   upvotes, no DM outreach to strangers. Platform self-promotion rules are read
   before each post; [reddit/PLAN.md](reddit/PLAN.md) treats that as a required
   step, not a footnote.
6. **Accounts are plans, not links.** Where a channel needs an account that does
   not exist, the copy says "to create" and carries a checklist.

## Source of truth

Read these before editing any claim:

- `README.md` — current scope and boundaries.
- `docs/alpha/known-limitations.md` — the public limitations list.
- `installer/README-FIRST.txt` — what the installer tells a first-time user.
- `VERSION` — currently `0.1.0-alpha.1`.

If copy here and the code disagree, the code wins. Fix the copy, and open an
issue if the disagreement is in the code.
