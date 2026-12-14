# Directory and platform matrix

Every channel, its real status, and what it costs to use. "To create" means it
does not exist. No link in this file is live except the GitHub ones.

| Platform | Type | Account | Status | Effort | Notes |
| --- | --- | --- | --- | --- | --- |
| GitHub repository | Source + releases | Exists | **Live**: https://github.com/ansalabs/ansa | Ongoing | The canonical link. Every other channel points here. |
| GitHub Releases | Distribution | Exists | To be published with `0.1.0-alpha.1` | 1h | Installer, portable ZIP, SHA256 checksums, release notes that lead with limitations. |
| GitHub Pages | Project site | Repo setting | **Not enabled**. Would be https://ansalabs.github.io/ansa/ | 2-4h | Enable only when the page exists. Do not link it before it resolves. |
| Hacker News | Show HN | To create | To post | 6h + thread time | One post, text-first, technical, honest. No repost campaign. See [../hacker-news/SHOW_HN.md](../hacker-news/SHOW_HN.md). |
| Product Hunt | Launch listing | To create (maker) | To create listing | 2h prep + 6h day | No upvote asks, no incentives, one account. See [../product-hunt/SUBMISSION.md](../product-hunt/SUBMISSION.md). |
| Reddit | Community posts | To create | To post, per-subreddit gated | 1h per sub | Rules check is mandatory and recorded. See [../reddit/PLAN.md](../reddit/PLAN.md). |
| X | Microblog | To create | To create | 1h setup | Short thread plus a few single posts. No hashtags. See [../x/PROFILE.md](../x/PROFILE.md). |
| Bluesky | Microblog | To create | To create | 30m | Mirror the X posts once the account exists. No automation that rewrites text. |
| Mastodon | Microblog | To create | To create | 30m | Pick an instance with a clear moderation policy. Same copy as Bluesky. |
| LinkedIn | Professional | To create | To post | 1h | Two posts, decision-focused. See [../linkedin/POSTS.md](../linkedin/POSTS.md). |
| Peerlist | Project launch | To create | To submit | 45m | See [../peerlist/SUBMISSION.md](../peerlist/SUBMISSION.md). |
| YouTube | Demo video | To create | Only if recorded properly | 4-6h | Script exists: [../youtube/SCRIPT.md](../youtube/SCRIPT.md). Skip rather than rush. |
| Discord | Community | To create | **Deferred to week 2 at the earliest** | 2h + ongoing | A server with no traffic is worse than no server. GitHub issues are the support channel until volume justifies one. |
| AlternativeTo | Software directory | To create | Candidate | 30m | Check whether the entry accepts an alpha; do not list it under a "Raycast alternative" framing. |
| LibHunt | Software directory | To create | Candidate | 30m | Usually Rust-tagged; check submission rules first. |
| Awesome-list PRs | Curated lists | GitHub account (exists via repo) | Candidate | 30m each | Read each list's contribution rules; several require the project to be established first. A declined PR is fine, a spammy one is not. |

## Rules that apply to all of them

1. **One account each.** No alt accounts, no colleagues posting the same link the
   same day, no "team" that is one person.
2. **Disclose authorship** in the body of the post, every time.
3. **Read the platform's self-promotion rules before posting** and note the date
   read in the relevant plan file. This is a required step, not a formality.
4. **No vote or upvote solicitation**, in any wording, on any platform, including
   in DMs and including "if you have a moment".
5. **No paid placement.** There is no budget and a paid boost on an alpha would be
   misleading about traction.
6. **No number that is not in the repository.** No download counts, no user counts,
   no "trending on X".
7. **One post per channel per day.** Replies do not count.

## Sequenced submission order

1. GitHub release (must exist first — every other link depends on it).
2. Hacker News, day 0.
3. X thread, day 0, same day, different audience.
4. Product Hunt, day +1.
5. Bluesky and Mastodon, day +1.
6. Reddit, day +2 onward, one subreddit at a time.
7. LinkedIn, day +3.
8. Peerlist, day +4.
9. YouTube, day +5, only if recorded.
10. Directories (AlternativeTo, LibHunt, awesome lists), week 2, spaced out.
11. Discord, week 2+, only if support volume justifies it.
12. GitHub Pages, whenever the page is real.

## Per-platform specs to verify at submission time

Sizes and limits change. Read the live form rather than a remembered number:
Product Hunt gallery dimensions and thumbnail shape, X image aspect and alt-text
field, YouTube thumbnail size, Peerlist project fields, and each subreddit's flair
requirements.
