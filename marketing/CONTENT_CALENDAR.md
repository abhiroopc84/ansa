# Content calendar — 30 days

Thirty consecutive days, counted from the start of release week, not from the
calendar. Day 1 is seven days before the release; Day 8 is release day; Day 30 is
three weeks after it. If a gate in [LAUNCH_CHECKLIST.md](LAUNCH_CHECKLIST.md) is
not closed, the window shifts and every day moves with it — the copy does not get
looser to make up the time.

Phases: **P0** release readiness (days 1-7) · **P1** launch (days 8-9) · **P2**
first week (days 10-15) · **P3** consolidation (days 16-26) · **P4** steady state
(days 27-30).

Day 8 carries three actions in sequence. Every other day carries one. Where a day
names an asset, that file is the source; where it names a screenshot, the path is
repo-relative.

| Day | Rel. | Phase | Action | Asset |
| --- | --- | --- | --- | --- |
| 1 | D-7 | P0 | Freeze the feature list. Read `README.md` and `docs/alpha/known-limitations.md` side by side; write down every disagreement between them. | [LAUNCH_CHECKLIST.md](LAUNCH_CHECKLIST.md) gate 2 |
| 2 | D-6 | P0 | Build the release: tag `0.1.0-alpha.1`, per-user installer, portable ZIP, SHA256 checksums. Announce nothing. | gate 1 |
| 3 | D-5 | P0 | Clean-profile install with no admin rights, then uninstall and reinstall to confirm `%LOCALAPPDATA%\Ansa` survives. Photograph the SmartScreen dialog. | gate 1 |
| 4 | D-4 | P0 | Fix the installer's stale documentation link, or correct the installer text to point at `docs/alpha/known-limitations.md`. | `installer/README-FIRST.txt` |
| 5 | D-3 | P0 | Write release notes that open with the limitations block, then the features. Do not soften either list. | [FAQ.md](FAQ.md) |
| 6 | D-2 | P0 | Select and caption the five cleared screenshots; export the Product Hunt gallery at the size the form asks for on the day. | [assets/README.md](assets/README.md) |
| 7 | D-1 | P0 | Create or verify every account. Read each subreddit's self-promotion rules and record the rule text and the date read. | [directories/PLATFORM_MATRIX.md](directories/PLATFORM_MATRIX.md), [reddit/PLAN.md](reddit/PLAN.md) |
| 8 | D0 | P1 | Publish the release and check every link logged out. Then post the Show HN text unedited. Then post the X thread with two screenshots. Stay in both threads. | release notes, [hacker-news/SHOW_HN.md](hacker-news/SHOW_HN.md), [x/LAUNCH_THREAD.md](x/LAUNCH_THREAD.md) |
| 9 | D1 | P1 | Publish the Product Hunt listing and post the founder comment immediately after. Mirror one post to Bluesky and Mastodon if those accounts were created. | [product-hunt/SUBMISSION.md](product-hunt/SUBMISSION.md), [FOUNDER_COMMENT.md](product-hunt/FOUNDER_COMMENT.md) |
| 10 | D2 | P2 | Reddit post #1, only in a subreddit whose rules allow it. Re-read the rules the same morning. | [reddit/PLAN.md](reddit/PLAN.md) Draft A |
| 11 | D3 | P2 | LinkedIn launch post. Reddit post #2 in a different subreddit, at least 24 hours after #1. | [linkedin/POSTS.md](linkedin/POSTS.md), [reddit/PLAN.md](reddit/PLAN.md) Draft B |
| 12 | D4 | P2 | Submit the Peerlist project. Then triage every issue opened so far and acknowledge each one. | [peerlist/SUBMISSION.md](peerlist/SUBMISSION.md) |
| 13 | D5 | P2 | Publish the demo video if it was recorded from the real app; otherwise skip it and record the skip in the decision log. | [youtube/SCRIPT.md](youtube/SCRIPT.md) |
| 14 | D6 | P2 | Answer the objection that actually dominated the week, in one short post, using the real thread's wording. | [x/POSTS.md](x/POSTS.md) D6 slot, [product-hunt/OBJECTIONS.md](product-hunt/OBJECTIONS.md) |
| 15 | D7 | P2 | Week-one follow-up: what broke, what got fixed, what is still open. No install numbers. | [x/POSTS.md](x/POSTS.md) D7 slot |
| 16 | D8 | P3 | Patch release if week one produced fixes worth shipping; otherwise post the changelog as a comment on the existing release. | release notes |
| 17 | D9 | P3 | Fold the recurring questions into [FAQ.md](FAQ.md) and `README.md`, then mention the change once, in one thread. | [FAQ.md](FAQ.md) |
| 18 | D10 | P3 | Technical write-up: the four search tiers and the golden relevance corpus, including how the held-out number is measured and what it does not prove. | [PRODUCT_POSITIONING.md](PRODUCT_POSITIONING.md) proof table, [x/POSTS.md](x/POSTS.md) D10 slot |
| 19 | D11 | P3 | Directory submission #1 (AlternativeTo or LibHunt), after reading its submission rules. Do not file the project under a competitor-alternative framing. | [directories/PLATFORM_MATRIX.md](directories/PLATFORM_MATRIX.md) |
| 20 | D12 | P3 | Directory submission #2, or an awesome-list PR if that list's contribution rules accept an alpha. One per day, never batched. | [directories/PLATFORM_MATRIX.md](directories/PLATFORM_MATRIX.md) |
| 21 | D13 | P3 | Keyboard-map post: Ctrl+Space, arrows, Ctrl+K, layered Escape. Illustrate with the search capture; do not annotate it with a control that is not visible. | `docs/alpha/screenshots/search/search-mixed.png` |
| 22 | D14 | P3 | Two-week dogfooding checkpoint: is there evidence yet? If not, the limitations file keeps saying there is not. Write the answer down either way. | `docs/alpha/known-limitations.md` |
| 23 | D15 | P3 | Windows specifics post: classic vs packaged discovery, and why a packaged switch is reported as a launch. | [x/POSTS.md](x/POSTS.md) D18 slot |
| 24 | D16 | P3 | Security-boundary post: DPAPI is user-bound, scripts are unsandboxed, one outbound request for link previews. | [FAQ.md](FAQ.md) security section |
| 25 | D17 | P3 | Triage sweep: label every open issue, close the ones that cannot be reproduced with a request for steps, and leave nothing unlabelled. | issue tracker |
| 26 | D18 | P3 | Decide on GitHub Pages: enable it and publish a real page, or remove the plan from the README. Do not leave a dead link in either. | [directories/PLATFORM_MATRIX.md](directories/PLATFORM_MATRIX.md) |
| 27 | D19 | P4 | Decide on Discord: open it only if support volume justifies it, otherwise state once that issues are the support channel. | [directories/PLATFORM_MATRIX.md](directories/PLATFORM_MATRIX.md) |
| 28 | D20 | P4 | Re-read every live asset against the code. Fix drift, and post a correction where a claim was already published. | [BRAND_GUIDELINES.md](BRAND_GUIDELINES.md), correction slot in [x/POSTS.md](x/POSTS.md) |
| 29 | D21 | P4 | Invite contribution on the open gates specifically: accessibility acceptance, dogfooding evidence, installer acceptance. Label the issues so they are claimable. | [FAQ.md](FAQ.md) contributing section |
| 30 | D22 | P4 | First-month review: issues opened, issues closed, what is still open, what ships next. No reach claims, no download numbers. | [LAUNCH_PLAN.md](LAUNCH_PLAN.md) measurement section |

## Cadence rules

- Maximum one post per channel per day. Replies do not count as posts.
- Every post has a named asset file. If the asset does not exist, the post does
  not happen.
- Any post that would need a number we cannot measure gets rewritten without the
  number.
- Sunday is a no-post day. Posting into a quiet feed is not worth the only day off
  from answering comments.
- If a scheduled day is missed, do not double up the next day. Drop the item, or
  move it to the end of the window and extend to 31 days — do not compress two
  posts into one hour.
