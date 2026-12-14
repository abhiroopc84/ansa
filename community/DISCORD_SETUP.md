# Ansa Discord server: setup runbook

**Status: the server does not exist yet.** This is the plan for creating it, not a
record of one that is live. There is no invite URL, no member count, no vanity URL
and no bot token in this document, and none should be added until they actually
exist. Anything that must be chosen at creation time is written as `<like this>`.

Discord is a convenience channel. GitHub stays the system of record:

| Purpose | Where it lives |
| --- | --- |
| Bug reports | GitHub Issues, https://github.com/ansalabs/ansa/issues |
| Feature requests | GitHub Issues, same tracker |
| Private vulnerability reports | GitHub Security Advisories, https://github.com/ansalabs/ansa/security/advisories |
| Release notes | GitHub Releases, https://github.com/ansalabs/ansa/releases |
| Long-term technical decisions | GitHub (issues, `docs/adr/`), never chat |
| Quick help and conversation | Discord |

A bug that exists only as Discord messages is not tracked and will be lost. The
first reply to any defect report in chat is a request to open an issue.

The project is maintained by *Ansa contributors*: no company, no paid support,
no SLA, no funding. Every recommendation below follows from that: the cheapest
configuration that a small volunteer team can actually keep correct.

---

## 1. Before you create anything

- [ ] One maintainer has 2FA enabled on their own Discord account. Without it the
      server can be taken over by a single stolen password, and Discord's account
      recovery is slow.
- [ ] You have the branding asset `assets/branding/ansa-512.png` (and the 1024
      version) from this repository. Do not create a new logo for Discord.
- [ ] You can read the repository's Settings and Security tabs (needed for the
      GitHub integration and for confirming advisories are enabled).
- [ ] You have read `SUPPORT.md`, `SECURITY.md`, `CODE_OF_CONDUCT.md` and
      `docs/alpha/known-limitations.md`. Support answers that contradict them are
      worse than no answer.
- [ ] You accept the distribution facts and will not embellish them: a per-user
      installer and a portable zip, **unsigned**, no auto-update, no crash
      reporter. Nothing in the server may promise otherwise.
- [ ] You know that `SUPPORT.md` currently says a chat community is planned but
      does not exist — that line is what the server opening changes (§13).

---

## 2. Server creation

Create the server with **Create My Own → For me and my friends**, then fix every
default. Do not use a "gaming" or "community" template; the presets add channels
and roles you would have to delete and cannot audit.

| Setting | Value | Why this value |
| --- | --- | --- |
| Server name | `Ansa` | The product name is the searchable term. No tagline in the name; the description carries that. |
| Server icon | `assets/branding/ansa-512.png` | Discord renders server icons inside a circle. Use the existing square mark at 512×512 (minimum accepted is 128×128; PNG, JPG or GIF; under 8 MB). If the circle crop clips the mark, export a padded 1024×1024 PNG — do not redesign the logo. |
| Server banner (optional) | `assets/branding/ansa-1024.png`-derived 960×540 | Banners require Server Boost Level 2. With no boosts this field is unavailable, so it is not part of the first hour. |
| Default notification settings | `Only @mentions` | A volunteer project cannot answer every message; this sets that expectation before the first ping. |
| System Messages Channel | `#mod-log` | Join messages in `#general` are noise, and in `#welcome` they push the actual instructions up the scrollback. `#mod-log` is staff-only, so joins stay visible to staff without exposing member activity publicly. |
| Content filter (explicit media) | `Scan media content from all members` | The only option that does not depend on someone having a role. Discord's filter is imperfect, but the weaker settings exempt exactly the new accounts most likely to post it. |
| Verification level | `Medium` (must be registered for more than 5 minutes) | Blocks the cheapest throwaway-account spam while keeping the join friction near zero for a real tester. Raise it only if a raid happens (§8). |
| 2FA for moderation actions | Off until a second moderator exists, then **On** | With one moderator it only locks that person out of recovery during an outage. With two, it protects every ban and role change. |

Do **not** enable: Server Widget, Discovery, Server Tag, or a public template
listing. Each one publishes the member list or the server to strangers, and none
of them helps an alpha.

---

## 3. Roles

Roles are listed top to bottom in the order they must sit in **Server Settings →
Roles**. Order matters for two reasons: colour is taken from the highest role, and
a member can never act on someone whose highest role is above their own.

Create them in this order (Discord inserts new roles *below* the one you duplicate
from; drag them into place afterwards):

### 3.1 `Maintainer`

- Colour: `#f7f7f7` (the light value already in `assets/branding/ansa-icon.svg`).
  A near-white name reads as "author" without inventing a brand colour.
- Display role members separately: **on**. Mentionable: **off**.
- Permission checkboxes — General Server Permissions:
  - Manage Server ✔
  - Manage Roles ✔ (see the warning below)
  - Manage Channels ✔
  - View Audit Log ✔
  - Manage Webhooks ✔ — required to create and rotate the release webhook (§9)
  - Manage Nicknames ✔ — impersonation cleanup
  - View Server Insights ✘ — no analytics worth having at this size
- Membership Permissions: Create Invite ✔, Kick Members ✔, Ban Members ✔,
  Timeout Members ✔
- Text Channel Permissions: Send Messages ✔, Send Messages in Threads ✔,
  Create Public Threads ✔, Manage Messages ✔, Manage Threads ✔,
  Embed Links ✔, Attach Files ✔, Read Message History ✔,
  Mention @everyone, @here and All Roles ✔
- Voice/Stage/Events: all ✘. No voice channels exist (§12).
- **Administrator: ✘.** Administrator ignores every channel override, cannot be
  constrained by AutoMod exemptions you did not grant, and makes audit-log entries
  read as "administrator action" rather than naming the permission used. For a
  team of volunteers sharing one server, `Manage Server` + `Manage Roles` covers
  everything and leaves a readable trail.
- `Manage Roles` caveat: a role with Manage Roles can only assign roles *below its
  own highest role*, and can only grant permissions it itself holds. That is the
  built-in limit; do not work around it by giving Administrator.

### 3.2 `Moderator`

- Colour: `#ffb454` (amber). Distinct from the near-white Maintainer colour at a
  glance, and legible on Discord's dark theme — unlike a mid-grey.
- Hoist: on. Mentionable: **off** (a mentionable staff role invites ping spam and
  lets anyone summon the whole team into an argument).
- Permissions:
  - View Audit Log ✔
  - Manage Messages ✔, Manage Threads ✔
  - Kick Members ✔, Ban Members ✔, Timeout Members ✔
  - Manage Nicknames ✔
  - Send Messages ✔, Read Message History ✔, Embed Links ✔, Attach Files ✔
  - Mention @everyone ✘
  - Manage Server ✘, Manage Roles ✘, Manage Channels ✘, Manage Webhooks ✘
- Why not `Manage Roles`: moderators do not need to grant roles, and a compromised
  moderator account that can grant `Maintainer` is a full takeover. Role changes
  are a maintainer action.
- Why not `Manage Webhooks`: any webhook in a staff channel can post as staff.
  Webhook creation stays with maintainers.

### 3.3 `Triager`

- Colour: `#08bdba` (teal accent). Hoist: on. Mentionable: off.
- Permissions: Manage Messages ✔, Manage Threads ✔, Read Message History ✔,
  Send Messages ✔. Nothing else.
- Purpose: greet, ask for a reproduction, move a conversation to a thread, close a
  stale thread. A triager cannot punish anyone, which is why the role is safe to
  hand to a contributor who has been helpful for a few weeks.
- `Manage Messages` is the minimum that allows pinning and deleting; Discord has
  no narrower "pin only" permission.

### 3.4 `Beta Tester`

- Colour: `#9aa0a6` (muted grey — visible, deliberately subordinate).
- No permissions at all. The role exists only as a key for the `BETA` category
  override (§4). Per-member channel overrides would work too, but they do not
  scale, are not visible in a role list, and leave no clean way to revoke access
  in one action.

### 3.5 `Bots`

- No colour, hoist off, mentionable off, no permissions.
- Bot permissions are granted per-bot at invite time (§10), not through this role.
  A shared "Bots" role with standing permissions is how a forgotten bot keeps
  posting for a year.

### 3.6 `@everyone` adjustments

A new server gives `@everyone` more than this community needs. In
**Server Settings → Roles → @everyone**, turn **off**:

| Permission | Why off |
| --- | --- |
| Create Invite | Members minting their own permanent invites is the main way a raid arrives and the main reason you cannot close the door later. Invites are a staff action. |
| Mention @everyone, @here and All Roles | Keeps the announcement channel meaningful. |
| Manage Messages / Manage Threads / Manage Channels / Manage Roles / Kick / Ban / Timeout | No member should hold moderation powers by default; if a permission is accidentally granted later, this list is the audit baseline. |
| Administrator | Never grantable to `@everyone`. |

Leave on: View Channels, Send Messages, Read Message History, Add Reactions,
Embed Links, Attach Files, Use External Emojis, Use Application Commands. These
are the ones a support conversation actually needs.

---

## 4. Channel layout

Seven public channels, not twenty. An empty channel is a signal that the project is
dead; a full one is a signal that nobody is reading it. Add a channel when a
conversation has outgrown an existing one, not in advance.

Channel types: **Text** unless marked. **Announcement** channels require
Community to be enabled (§7) and are the only ones other servers can follow.

### Category: `START HERE` (read-only)

| Channel | Type | Purpose | Overrides |
| --- | --- | --- | --- |
| `#welcome` | Text | What Ansa is, where to get it, where to ask. Copy from `COMMUNITY_GUIDELINES.md`. | `@everyone`: Send Messages ✘, Create Public Threads ✘, Add Reactions ✘. `Maintainer`: Send Messages ✔. |
| `#rules` | Text | The ten rules, plus the link to GitHub. This is the channel Rules Screening points at. | Identical to `#welcome`. |
| `#announcements` | Announcement | Releases, breaking changes, project status. Written by hand from `ANNOUNCEMENT_TEMPLATES.md`. | `@everyone`: Send Messages ✘. `Maintainer`: Send Messages ✔, Manage Messages ✔ (needed to publish/crosspost). |
| `#releases` | Announcement | Machine-posted release links only. Never hand-edited. | Same as `#announcements`, plus the webhook in §9. |

Why two announcement channels: a webhook that fails silently is invisible if the
only release channel is machine-fed. `#announcements` is the human channel of
record; `#releases` is a convenience mirror of GitHub Releases.

### Category: `COMMUNITY`

| Channel | Type | Purpose | Overrides |
| --- | --- | --- | --- |
| `#general` | Text | Anything about Ansa that is not a support request. | Inherit from `@everyone`. Slow mode 10s: enough to blunt a wall-of-text spam run without making conversation awkward. |
| `#help` | Text | "It does not launch / my hotkey is taken / how do I build it". | Create Public Threads ✔, Send Messages in Threads ✔ (inherited). Questions become threads so the channel stays scannable. |
| `#development` | Text | Building from source, PRs, architecture questions. Behaviour questions that turn into design decisions get redirected to GitHub. | Inherit. No overrides. |

Three talking channels is the whole public surface. Support requests posted in
`#general` are moved, not answered there — otherwise `#help` becomes decorative
and every answer is unsearchable.

### Category: `BETA`

| Channel | Type | Purpose | Overrides |
| --- | --- | --- | --- |
| `#beta-testing` | Text | Cohort coordination: who is testing which build, what broke, what to re-test. | `@everyone`: View Channel ✘. `Beta Tester`: View Channel ✔, Send Messages ✔, Read Message History ✔, Attach Files ✔. `Maintainer`/`Moderator`: View Channel ✔. |

Gate the *category*, not the channel: a new channel added under `BETA` inherits
the same gate automatically, which is the one place a mistake is cheap.

### Category: `STAFF` (private)

| Channel | Type | Purpose | Overrides |
| --- | --- | --- | --- |
| `#mod-log` | Text | One line per moderation action: who, what, where, why, link. Also receives AutoMod alerts. | `@everyone`: View Channel ✘. `Maintainer`: View ✔, Send ✔, Manage Messages ✔. `Moderator`: View ✔, Send ✔. `Triager`: ✘ (a triager should not read other people's cases). |
| `#staff` | Text | Coordination, handover, "who is around this week". | Same as `#mod-log`, minus AutoMod alerts. |

There is deliberately **no** `#security` channel and no `#bugs` forum:

- A private Discord channel is not a disclosure channel. It has no audit trail the
  reporter can see, no CVE path, and no guarantee that the people reading it are
  the people who can fix it. Security reports go to GitHub Security Advisories.
- A `#bugs` forum duplicates the issue tracker. Two trackers means confirmed bugs
  get fixed in neither, and it breaks the rule that confirmed bugs live on GitHub.

---

## 5. Channel settings that are not permissions

| Channel | Setting | Value | Why |
| --- | --- | --- | --- |
| `#general` | Slow mode | 10 seconds | Slows a spam burst to a trickle; invisible in normal conversation. |
| `#help` | Slow mode | Off | People often need to paste a second message with a screenshot. |
| `#help` | Default thread slow mode | Off | Threads are where the actual debugging happens. |
| `#development` | Default thread slow mode | Off | Same. |
| all text channels | Default notification | Only @mentions | Inherited; set once at category level. |
| all channels | "Hide after inactivity" | Off | Hidden channels look like deleted ones and generate "where did it go" questions. |
| `#announcements`, `#releases` | "Send/@mention" | `@everyone` cannot send | §4. |

Topic lines (Channel → Edit Channel → Topic) are the cheapest documentation in
Discord: they show under the channel name. Use them.

- `#help` → `Ask here, get an answer when someone is awake. Bugs belong on GitHub: github.com/ansalabs/ansa/issues`
- `#development` → `Building from source, PRs and design questions. Decisions get recorded on GitHub.`
- `#beta-testing` → `Ansa 0.1.0-alpha.1, Windows 11 x64. Unsigned installer or portable zip. Follow the beta instructions before reporting.`

---

## 6. Permission model, in one page

Three layers apply, in order: **role → category → channel**. Channel beats
category, category beats role. A member's effective permission is the union of
their roles, minus any deny.

Rules for maintaining it:

1. **Overrides live on categories, not individual channels.** One `@everyone`
   deny on `START HERE` covers four channels; four per-channel denies drift the
   moment someone adds a channel and forgets.
2. **Grey slash means inherit, not deny.** In the channel permission UI a ✔ is
   allow, a ✘ is deny, and the grey slash is neutral. Setting a channel to neutral
   does not remove a category deny — it inherits it. When you intend to open a
   channel inside a locked category, you must set an explicit ✔.
3. **Deny wins at the same level, and the highest level wins overall.** A ✔ at
   channel level beats a ✘ at category level; a ✘ at channel level beats a ✔ at
   role level. Use channel-level ✘ only for a single channel that must be shut
   while the category stays open (a raid, see §8).
4. **`Manage Roles` cannot escalate.** It can only grant permissions the actor
   holds and roles below the actor's highest role. This is why Maintainer holds it
   and nobody else does.
5. **Every override must have a stated reason.** If you cannot write the reason in
   the channel topic or `#mod-log`, the override is probably unnecessary.

Minimum-necessary summary — the small set that actually needs a decision:

| What | Minimum | Full version | Why not more |
| --- | --- | --- | --- |
| Posting in `#general`/`#help` | `@everyone` + View/Send/History | — | Anything more (Manage Messages, mentions) is a moderation power, not a posting power. |
| Reading `#mod-log` | Maintainer, Moderator | — | Triagers do not need other people's cases. |
| Reading `#beta-testing` | `Beta Tester` role | — | A public beta channel is a public channel; testers report specific configs. |
| Creating webhooks | Maintainer | — | A webhook can post as staff in any channel it targets. |
| Banning | Moderator | — | Kick is reversible by re-invite; ban is the escalation, and it needs a second person to be appealable (`MODERATION.md` §5). |

---

## 7. Onboarding

### 7.1 Enable Community

**Server Settings → Enable Community** (may appear as a banner at the top of the
settings list). Discord will ask for a verification level of at least Low, the
explicit-media filter set to scan, and channels for rules and updates. Point them
at `#rules` and `#announcements`.

Community is required for Announcement channels, Rules Screening, the Welcome
Screen and Onboarding. It also means Discord may surface the server in Discovery
if you switch that on — leave Discovery off.

### 7.2 Rules Screening

**Server Settings → Onboarding → Rules Screening** (older clients show this as
"Membership Screening" under Moderation). Paste the ten rules from
`COMMUNITY_GUIDELINES.md`, set the checkbox text to something concrete, and
enable **Require members to accept the rules before they can send messages**.

Screening text:

```text
By staying in this server you agree to the ten rules above and to Discord's Terms
of Service. Ansa is alpha software maintained by unpaid contributors: no SLA, no
paid support. Bugs and feature requests go to GitHub Issues, never here.
```

Why screening matters more than it looks: it is the only point where a new
account is forced to read anything. It costs a real person one click and costs an
automated joiner a state machine.

### 7.3 Default channels

In **Onboarding → Default Channels**, select exactly: `#welcome`, `#rules`,
`#help`. Not `#general`.

Default channels are what a screened-in member sees first. `#general` as a
default puts new members in the middle of a conversation with no context and no
route to help; `#help` as a default makes asking the obvious first action.

### 7.4 Onboarding prompts (optional, two only)

| Prompt | Type | Options |
| --- | --- | --- |
| "What brings you here?" | Multiple choice, required: no | `Using Ansa` · `Building from source` · `Reporting a bug` · `Just looking` |
| "Which Windows build?" | Multiple choice, required: no | `Windows 11` · `Something else (tell us in #help)` |

Answers are visible to staff only if you enable that in the prompt settings.
Do not add prompts that ask for hardware, employer or location: none of it
changes an answer, and collecting it creates a data-handling obligation the
project has no capacity to meet.

### 7.5 Welcome Screen

**Server Settings → Welcome Screen**. Requires Community.

- Description: `Ansa is a free, open-source, local-first keyboard launcher for
  Windows 11. Alpha 0.1.0-alpha.1, no account, no webview, no telemetry.`
- Recommended channels: `#rules`, `#help`, `#announcements` (maximum is five; use
  three so the list is not a menu).

The Welcome Screen is the last surface a member sees before screening, so it must
not describe features the alpha does not have. Cross-check anything you write
against `docs/alpha/known-limitations.md`.

---

## 8. AutoMod, raids and spam

### 8.1 Rules

**Server Settings → Safety Setup → AutoMod → Create** (older clients list AutoMod
directly in the settings sidebar). Seven rules. Each one is either a real incident
class for a developer community or it is not here.

| # | Rule name | Type | Trigger | Actions | Exempt | Why |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `invite-links` | Keyword | Custom keywords: `discord.gg/*`, `discord.com/invite/*`, `discordapp.com/invite/*`, `dis.gd/*` | Block message; send alert to `#mod-log` | Maintainer, Moderator, Bots | Advertising another server is the most common drive-by spam. Members who genuinely need to share an invite can ask a moderator. |
| 2 | `suspicious-links` | "Suspicious link filter" | Built-in detection | Block message; send alert to `#mod-log` | Maintainer, Bots | Catches the free-Nitro and token-stealer links aimed at developers. It has false positives on URL shorteners, so no timeout: a blocked message is cheap, a wrongful timeout is not. |
| 3 | `flagged-words` | Keyword preset ("Commonly flagged words") | Built-in preset | Block message; send alert to `#mod-log` | None | No timeout. Technical vocabulary produces false positives and this server has no second moderator to review them. |
| 4 | `mention-spam` | Mention spam | 5 mentions in the shortest window the UI allows | Block message; timeout 10 minutes | Maintainer, Moderator, Bots | Five is the lowest offered. A legitimate message rarely mentions five people; a spam bot does it in one line to farm notifications. |
| 5 | `message-spam` | Spam content | Built-in rapid-message detection | Block message; timeout 10 minutes | Maintainer, Moderator, Bots | Wall-of-text and repeated-line floods. Timeout is short because the same rule catches an enthusiastic paste. |
| 6 | `impersonation-names` | Member profile | Custom keywords: `ansa staff`, `ansa support`, `official support`, `moderator`, `administrator` | Block message; send alert to `#mod-log` | Maintainer, Moderator | There is no company and no official support desk, so any "official support" name is a scam setup. Profile filtering catches the name before the first message. |
| 7 | `credential-paste` | Keyword | Custom keywords: `ghp_*`, `github_pat_*`, `gho_*`, `sk-*`, `AKIA*`, `-----BEGIN * PRIVATE KEY-----`, `password=` | Block message; send alert to `#mod-log` | Maintainer, Bots | Blocks the most common credential shapes before they are indexed by scrapers. It is a speed bump, not a guarantee — a determined paste can be split across messages, which is why rule 4 of the guidelines forbids it outright. |

Notes that matter operationally:

- AutoMod acts on the message, not the member's intent. Every rule that blocks is
  configured to alert, so a false positive is visible within minutes.
- Only rules 4 and 5 apply a timeout; both are short (10 minutes). AutoMod timeouts
  can be set as high as 28 days, and that is exactly the setting not to use when
  nobody is watching the log.
- Exempt roles are the staff roles and the bot role. Do not exempt `@everyone`
  from any rule, and do not exempt a role you hand out casually: exemptions are
  permissions.
- Discord caps custom regex AutoMod rules at a small number per server; keyword
  wildcards (`*`) cover the cases here without spending that budget.
- AutoMod cannot inspect attachments, and it cannot retract a message that was
  already sent. Rule 4 in the guidelines and the pinned warning in `#help` carry
  the cases AutoMod misses.

### 8.2 Raid and spam posture

Default posture: **invite-only, no public listing, no voice**.

- Invites: create them **per cohort** — 25 uses, 7 days — and revoke them when the
  cohort closes (**Server Settings → User Management → Invites → Revoke**). Never
  post a "never expires" invite in `#welcome`; a permanent public invite is the
  single most common cause of a raid.
- Only Maintainer and Moderator hold `Create Invite`, so a leaked invite is
  traceable to a person in the audit log.
- Vanity URL: requires Server Boost Level 3, which the project does not have and
  should not ask for. Do not promise `discord.gg/ansa`.
- DM and spam protection: **Safety Setup → DM & Spam Protection → Safe Direct
  Messaging: "Scan messages from members without a role"**. It filters the
  obvious scam DMs sent by new accounts without touching conversations between
  established members.

Raid response, in order, first five minutes:

1. **Delete active invites** (User Management → Invites → Revoke all) and stop
   posting new ones. This closes the door; it does not remove the people already
   inside.
2. **Raise Verification Level to Highest** (verified phone). This is the only
   setting that stops new accounts joining during an active raid.
3. **Set `#general` slow mode to 60 seconds.** Spam becomes a queue you can delete
   faster than it is produced.
4. **If spam continues, deny `Send Messages` at the `#general` channel level only**
   (channel ✘ beats the category ✔). One channel, revert within 24 hours; a
   server-wide lockdown with no stated end time is how communities die.
5. **Log every ban in `#mod-log` with the reason `raid`,** even when it is twenty
   of them in a row. Banning without a log makes the inevitable appeal impossible
   to answer.

Do not use `@everyone` to announce a raid. It multiplies the noise and tells the
raiders they succeeded.

---

## 9. GitHub integration

Two mechanisms exist, and only one of them is worth setting up at alpha.

### Option A: Discord's built-in GitHub integration

**Server Settings → Integrations → GitHub** (if the client offers it; Discord has
removed and re-added integrations before, so check what is actually in the list
before planning around it).

- Pros: a few clicks, no repository admin rights needed, posts as a `GitHub` bot.
- Cons: a fixed and narrow event set (typically commits, issues, pull requests),
  one repository per channel, no control over formatting, and **no release
  events**. It also posts under its own identity, which means channel overrides
  do not apply to it.
- Verdict: fine for `#development` chatter if it happens to exist. Not a release
  pipeline.

### Option B: a channel webhook fed by the repository

This is the path that actually works for releases, and it has one irreducible
limitation worth stating plainly:

> **Webhooks must be configured by hand, twice, by someone with admin rights on
> both sides.** There is no OAuth flow in which a Discord server subscribes itself
> to a GitHub repository, and no way to ship the configuration in the repository
> as an installable thing. A maintainer with repository admin opens **Settings →
> Webhooks → Add webhook**, pastes the Discord channel webhook URL as the payload
> URL, picks the content type and events, and maintains it by hand forever. The
> URL is a bearer credential: anyone who reads it can post to that channel.

The second half of the limitation is a shape mismatch: GitHub's JSON payload has
`action`, `release`, `repository` keys and no top-level `content` or `embeds`, and
Discord's webhook endpoint rejects a body with neither. A raw repository webhook
pointed at a Discord URL returns an error rather than a message. Something has to
reshape the body — a GitHub Actions step, or a small relay.

Recommended shape, in this repository:

1. In Discord: **Edit Channel → Integrations → Webhooks → New Webhook** on
   `#releases`. Name it `GitHub`, upload the 512 icon, and copy the URL once.
2. In GitHub: **Settings → Secrets and variables → Actions → New repository
   secret**, name `DISCORD_WEBHOOK_URL`, paste the URL. Secrets are masked in logs;
   a URL pasted into a workflow file is public forever, including in forks.
3. Add a workflow triggered by `release: types: [published]` that posts a JSON body
   with `content` and/or `embeds` populated from the release payload — the same
   fields `ANNOUNCEMENT_TEMPLATES.md` uses by hand.
4. Restrict the webhook to `#releases`. A webhook that can post in `#announcements`
   can impersonate a maintainer announcement.
5. Rotate by deleting the webhook in Discord and creating a new one. Deleting the
   repository secret alone does not revoke the URL.

Do not enable issue or comment events into public channels at alpha. It converts
every new issue into a notification, including the ones that are noise, and it
trains people to mute the channel that release notes arrive in.

### 9.1 Release-notification flow

1. Merge, tag, and publish the GitHub Release. The release page is the source of
   truth; nothing is announced before it exists and CI is green.
2. The workflow posts to `#releases` with version, date, what changed, install
   instructions and the known-limitations link.
3. A maintainer posts the same content to `#announcements` by hand, using the
   template, adding one sentence of human context ("this fixes the hotkey
   conflict people hit last week").
4. If the webhook fails: do not debug it in public. Post the announcement by hand,
   note the failure in `#staff`, and fix the workflow.
5. Never announce a release that exists only on Discord. If the release page is
   missing, the announcement is premature, not the other way around.

Install instructions at 0.1.0-alpha.1 are in `docs/INSTALLATION.md`: the per-user
`ANSA-Setup-0.1.0-alpha.1-x64.exe` installer or the portable zip, both unsigned and
both accompanied by `SHA256SUMS.txt`. There is no auto-update: a fix reaches
somebody only when they download the next build. Any release message that implies
otherwise is wrong, and people will notice when the download does not exist.

---

## 10. Bots

**Default: zero bots.** Webhooks are not bots and need no invite. Every bot added
is a standing permission grant that nobody re-reads.

If a bot is genuinely needed — the realistic case is granting `Beta Tester` from a
slash command, or a GitHub relay that cannot be done as a webhook — the invite URL
must be built as follows:

| Field | Value | Why |
| --- | --- | --- |
| Scopes | `bot`, `applications.commands` | `applications.commands` is required for slash commands; `bot` is required only because the bot must exist in the guild. No `identify`, no `guilds.join`. |
| Permissions integer | `84992` | View Channels (1024) + Send Messages (2048) + Embed Links (16384) + Read Message History (65536). This posts and reads its own context and nothing else. |
| Add `Manage Messages` (`93184`) only if | the bot must delete its own stale messages | Deleting other people's messages is moderation, which belongs to humans. |
| Add `Manage Roles` only if | it must assign `Beta Tester` at scale | Then place the bot's role directly beneath `Beta Tester`; it still cannot grant any role above itself, which is the built-in guardrail. |
| Administrator | Never | It bypasses every override in §6 and makes the audit log useless. |
| Public Bot | Off | Otherwise anyone can invite it to their own server and use your bot's identity. |
| Requires OAuth2 Code Grant | Off | Nothing here needs a code exchange. |
| Privileged intents | Message Content **off**, Server Members **off**, Presence **off** | Slash commands do not need message content. Turning it on grants the bot read access to every message in every channel it can see — a data exposure with no benefit. Server Members only if role sync is implemented as member events. |

After any bot update, re-check **Server Settings → Integrations → <bot> →
Permissions**. Bots request new permissions on update and the grant persists.

---

## 11. First-hour checklist

Do these in order. Each one has a verification step; if the verification fails,
stop and fix it rather than continuing.

1. Create the server (`Ansa`), upload the 512 icon, set default notifications to
   `Only @mentions`. **Verify:** the icon is not cropped into the mark.
2. Delete the default `#random` and voice channels and the default roles you will
   not use. Keep `#general` — it is reused in the `COMMUNITY` category.
   **Verify:** the channel list contains only `#general` and the default `Text
   Channels`/`Voice Channels` categories you are about to repurpose.
3. Create the four categories and the channels in §4, with topics.
   **Verify:** `STAFF` and `BETA` are invisible to a non-staff test account.
4. Create roles in the order §3 gives, with colours and hoists.
   **Verify:** the role list order is Maintainer, Moderator, Triager, Beta Tester,
   Bots, above `@everyone`.
5. Apply the `@everyone` removals in §3.6. **Verify:** a test account cannot
   create an invite.
6. Set the category overrides in §4. **Verify:** with a second account holding
   only `@everyone`, `#welcome` is readable but not writable, and `#mod-log` does
   not appear in the list.
7. Enable Community. **Verify:** `#announcements` offers the "Announcement" channel
   type and a Publish action.
8. Add the ten rules to Rules Screening, enable acceptance. **Verify:** an account
   that has not accepted cannot send a message in `#general`.
9. Set default channels to `#welcome`, `#rules`, `#help`; fill the Welcome Screen.
   **Verify:** a fresh join lands with those three visible.
10. Set Verification Level Medium, media scan on all members, Safe Direct
    Messaging on members without a role.
11. Create the seven AutoMod rules. **Verify:** from a test account, post
    `discord.gg/test` in `#general` — it must be blocked and appear in `#mod-log`.
12. Create one 25-use, 7-day invite for the first cohort. **Verify:** it appears in
    User Management → Invites with the right expiry, and delete any other invite.
13. Create the `#releases` webhook, store the URL as the `DISCORD_WEBHOOK_URL`
    repository secret, and send one test POST (a `curl` from your machine or a
    `workflow_dispatch` run). **Verify:** the test message appears with the
    `GitHub` name and the icon, and the URL appears nowhere in the repository.
14. Post `#welcome` and `#rules` from `COMMUNITY_GUIDELINES.md`, pin nothing (the
    channel is short enough to read).
15. Save a **Server Template** (**Server Settings → Server Template**) with no
    messages included, and note its identifier in `#staff`. **Verify:** the
    template lists the roles and channels you created.
16. Write the first entry in `#mod-log`: `server created, <date>, <maintainer>`
    with the settings chosen. This is the baseline every later change is compared
    against.

Then: staff the server before you invite anyone. A server with rules and no
moderator is a server where the first bad message sets the tone.

---

## 12. What is deliberately not configured

- No voice or stage channels. No use case at alpha, and voice adds a raid surface
  plus a moderation duty nobody signed up for.
- No public invite, no Discovery, no Server Tag, no widget.
- No vanity URL (requires Boost Level 3).
- No `#security` channel, no `#bugs` forum (§4).
- No donator, sponsor or "supporter" role. There is no funding, and a role that
  implies influence over a volunteer project causes more conflict than it prevents.
- No bot that mirrors issues into channels. Two systems drift, and the mirrored
  copy is always the stale one.
- No custom emoji or sticker pack until someone actually needs one; each is an
  asset to license and maintain.

## 13. Repository follow-ups this plan assumes

These are code and documentation changes, not Discord settings. They are listed so
the server is not the only place the truth lives.

- `SUPPORT.md` says "A chat community is planned but **does not exist yet**" and
  names GitHub Issues as the single support channel. That paragraph must be
  rewritten in the same change that publishes the first invite, or the repository
  will keep telling people not to come here.
- `SUPPORT.md` links documentation that is not all present in the tree yet
  (`docs/KNOWN_LIMITATIONS.md`, `docs/TROUBLESHOOTING.md`, `docs/FAQ.md` at the
  time of writing). Until those land, link `docs/alpha/known-limitations.md` and
  `docs/INSTALLATION.md` in Discord; a support answer that points at a 404 is
  worse than a short one.
- `CODE_OF_CONDUCT.md` routes conduct reports through GitHub's private reporting
  (Advisories, title starting `Code of Conduct`). `#rules` must point at that
  document, and moderators must know it exists — otherwise Discord enforces one
  standard and the repository another.
- `.github/workflows/release.yml` builds, checksums and publishes the release but
  has no Discord step. The `#releases` post described in §9 is an addition to that
  workflow, not a second pipeline.
- A `community/README.md` linking these four files is worth adding once the server
  exists; a playbook nobody can find is not a process.
- Until the workflow step exists, releases are announced by hand from
  `ANNOUNCEMENT_TEMPLATES.md`.
