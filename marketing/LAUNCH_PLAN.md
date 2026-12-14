# Launch plan — Ansa 0.1.0-alpha.1

Goal: get a truthful first public release in front of Windows 11 users who will
actually run an alpha and file useful bugs. Not a spike. Not a vanity number.

## What "launched" means here

- A tagged `0.1.0-alpha.1` GitHub release with the per-user installer, the
  portable ZIP, SHA256 checksums and release notes that lead with the
  limitations.
- A Show HN post, one Product Hunt listing, posts in a short list of subreddits
  whose rules permit it, and posts from accounts opened for this purpose.
- Every claim in every post traceable to the repository.

## Phases

### Phase 0a — Release readiness (days 1-7 of the calendar)

Nothing is published in this phase except the release itself.

Exit criteria:

- [ ] Release artifacts exist and have been installed and run on a clean Windows
      11 x64 profile, including the uninstall/reinstall data-survival path.
- [ ] `docs/alpha/known-limitations.md` is current and linked from the release
      notes.
- [ ] A `docs/KNOWN_LIMITATIONS.md` exists for the installer's link, or the
      installer text is corrected to the real path. (The installer currently
      points at a path that does not exist in the tree.)
- [ ] Release notes state: unsigned binary, SmartScreen warning, no auto-update,
      Windows 11 x64 only.
- [ ] Screenshots in [assets/README.md](assets/README.md) reviewed for anything
      that implies an unimplemented feature.

### Phase 0b — Accounts and rules (also inside days 1-7, in parallel with the gates)

- Open the accounts that need to exist (see the matrix in
  [directories/PLATFORM_MATRIX.md](directories/PLATFORM_MATRIX.md)). Open them
  early enough to fill in a profile, not the morning of the launch.
- Read the rules of every subreddit on the shortlist. Record the rule text and
  the date read in [reddit/PLAN.md](reddit/PLAN.md). A subreddit that requires
  prior participation is either skipped or entered weeks earlier with real
  comments on other people's posts — not with a launch post.
- Prepare the Product Hunt gallery from real captures only.
- Do not tease a date you cannot hold. If the build is not ready, the calendar
  slips; the copy does not get softer.

### Phase 1 — Launch day (day 8; Product Hunt on day 9)

Order matters, because Hacker News and Product Hunt both want the same morning
and neither rewards a split attention span.

1. **Release first**, early morning, so every link in every post resolves.
2. **Show HN** at the start of the US working day. One post, first person,
   technical, honest about limitations. Then sit in the thread for hours and
   answer everything.
3. **Product Hunt** the following day, not the same day. A PH listing with the
   maker absent from the comments is a wasted listing.
4. **Reddit** spread across the following days, one subreddit at a time, only
   where the rules allow it.

### Phase 2 — Week one (days 10-15)

- Reply to every issue and every technical question, including the hostile ones.
- Convert recurring questions into [FAQ.md](FAQ.md) entries and README fixes.
- Post one follow-up per channel at most: what broke, what got fixed. No
  "thank you for the support" post with a download number, because there is no
  way to measure downloads honestly beyond GitHub's counters.

### Phase 3 — Consolidation and steady state (days 16-30)

- Ship a patch release if the week produced fixes worth shipping.
- Write the technical post (search ranking tiers and the relevance corpus is the
  strongest candidate) for the audience that arrived from HN.
- Triage every report into a labelled issue. "No disposition yet" is an
  acceptable state as long as it is visible.

## Channel sequence and account status

| Channel | Account | Sequence |
| --- | --- | --- |
| GitHub release | Exists (repo is public) | Day 0, first |
| Show HN | HN account required — to create | Day 0, morning US |
| Product Hunt | Maker account + listing — to create | Day +1 |
| Reddit | Account required — to create, must have age/karma for some subs | Day +2 onward |
| X | Account — to create | Day 0, thread mirrors the HN text |
| Bluesky / Mastodon | Accounts — to create | Day +1 |
| LinkedIn | Account — to create | Day +2 |
| Peerlist | Account — to create | Day +3 |
| YouTube | Channel — to create, only if the demo is recorded | Day +5 |
| Discord | Server — to create, only after there is a reason for it | Week 2, at the earliest |
| Project site (GitHub Pages) | Pages not enabled — to enable | Before day 0 if possible; not a blocker |

## Risk register

| Risk | Reality | Response |
| --- | --- | --- |
| SmartScreen blocks the installer | The binary is not code-signed | Say it in the release notes, in the installer README, in the PH comment and in the HN text. Offer the portable ZIP and the build-from-source path. Never tell people to click through a warning without explaining why it appears. |
| "Alpha" gets read as "unusable" | It is an alpha with open gates | Lead with what works, list what does not in the same paragraph. Point at `docs/alpha/known-limitations.md` rather than defending. |
| HN reads it as a Raycast clone | There is no extension runtime, no macOS build and no parity claim | Say that in the first two sentences of the HN text. It is the most credible thing about the project. |
| Reddit removes the post | Many subs ban launcher self-promo | Read the rules first; ask mods when unclear; skip the sub if the answer is no. Getting removed is a wasted week and a bad look. |
| Bug reports arrive faster than fixes | One maintainer, no crash reporting | Publish a triage expectation: acknowledgement, label, no promised date. Do not promise a fix cadence you cannot hold. |
| A screenshot shows a feature that is half-wired | Desktop coverage is partial | Use only the five captures in [assets/README.md](assets/README.md), and caption them with what the frame actually shows. |
| Someone asks "is it safe to run scripts" | Scripts run with user privileges, unsandboxed | Answer directly in the first line. That is in [FAQ.md](FAQ.md) and in the HN text. |

## What we will not do

- No upvote requests, no "support us on PH" DMs, no vote trading, no launch
  groups, no incentivised reviews.
- No cross-posting the same text to five subreddits in an hour.
- No sockpuppet comments, no seeded "I've been using this for weeks" testimonials.
  Nobody has used it for two weeks. That is stated in the limitations.
- No countdown or "limited" framing.
- No bought placement, no paid newsletter.
- No claim that a community exists before it does.

## Measurement without telemetry

There is no analytics and there will not be any. So:

- **Signal we can read:** issues opened with reproduction steps, discussion
  quality in the HN/PH threads, stars and forks on GitHub, and whether people
  come back to argue about a specific behaviour.
- **Signal we cannot read:** installs, retention, daily active users, crash rate.
  Do not estimate these, and do not let anyone quote an estimate.
- **The honest summary at day 30:** what people reported, what got fixed, what is
  still open. Nothing about reach.

## Decision log to fill in as it happens

| Date | Decision | Why |
| --- | --- | --- |
|  | Code signing deferred for alpha |  |
|  | Pages site not enabled before launch |  |
|  | Subreddits declined after rules check |  |
