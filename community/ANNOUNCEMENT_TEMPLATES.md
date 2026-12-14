# Announcement templates

Copy-paste drafts for `#announcements` (written by a maintainer) and `#releases`
(posted by the GitHub webhook). One template per event; do not improvise a
structure under time pressure.

**Status:** nothing here has been posted. The server does not exist yet, and
`.github/workflows/release.yml` publishes the GitHub release but has no step that
posts here. Every link below is a repository URL that actually exists — do not add
others until they do.

## House rules for announcements

- **One message per event.** A thread under the announcement for questions; the
  announcement itself is not a conversation.
- **Discord's limit is 2000 characters per message.** Every template below fits.
  If a draft exceeds it, the content belongs in a GitHub release, not in chat.
- **`@everyone` is for two things only:** a security advisory, and a release that
  breaks existing behaviour. Everything else posts with no mention.
- **Never announce what is not public.** The GitHub release page exists first, CI
  is green, then the message.
- **Always say "alpha", and say what it means here.** Build `0.1.0-alpha.1`,
  Windows 11 x64, unsigned installer or portable zip, no auto-update, no crash
  reporter. An announcement that omits this produces support requests the project
  cannot answer.
- **No emoji decoration, no exclamation marks.** The launcher's own tone is calm;
  the announcements should read like the same project.
- **Correct errors with an edit plus `(edited)`-worthy clarity**, not a deletion.
  Deleting an announcement people have already read is how rumours start.

---

## 1. Alpha release

```text
Ansa 0.1.0-alpha.1 — <date>

<One sentence on what this build is, in plain terms. Example shape: "First
alpha of the Windows launcher: search, launch, calculator, clipboard history,
snippets.">

Changed
- <user-visible change>
- <user-visible change>

Fixed
- <defect with a link to its issue>

Known limitations
- Unsigned: SmartScreen warns on first run. Verify SHA256SUMS.txt.
- No auto-update and no crash reporter.
- <the one or two limitations most likely to surprise someone this release>

Install: https://github.com/ansalabs/ansa/tree/main/docs
Release notes: https://github.com/ansalabs/ansa/releases

Ansa is alpha software maintained by unpaid contributors. There is no support
desk and no fix-by date. Bugs: https://github.com/ansalabs/ansa/issues
```

Why it is shaped this way: "changed / fixed / known limitations" is the order
people scan for, and putting the limitations above the install link means someone
reads them before they run an unsigned binary.

## 2. `#releases` webhook payload

Shape for the workflow triggered by `release: types: [published]`. `content` is the
fallback line; `embeds` carries the detail. A body with neither is rejected by
Discord.

```json
{
  "username": "GitHub",
  "content": "Ansa <tag> published — alpha, Windows 11 x64 only.",
  "embeds": [
    {
      "title": "Ansa <tag>",
      "url": "https://github.com/ansalabs/ansa/releases/tag/<tag>",
      "color": 572858,
      "description": "<release body, truncated to 3800 characters>",
      "footer": { "text": "Alpha, unsigned. No auto-update, no crash reporter." },
      "timestamp": "<release published_at, ISO 8601>"
    }
  ]
}
```

Field notes:

- `color` is a decimal integer; `572858` is `#08BDBA`, the same accent the `Triager`
  role uses. The icon itself is monochrome (`#101010`/`#f7f7f7`), so this is a
  legibility choice, not a brand token. Change the hex, not the decimal, and
  convert it once.
- `description` is capped well below Discord's 4096-character embed limit so a long
  release body cannot fail the post. Truncate at 3800 and link out.
- Do not set `username` to a person's name. The webhook is `GitHub` or the release
  is mistakable for a maintainer speaking.

## 3. Beta cohort opening

```text
Beta cohort <n> — <date>

Looking for <count> people to run Ansa 0.1.0-alpha.1 as a daily launcher for
seven days on Windows 11 x64 and report what breaks.

What it takes
- A machine you can afford to have break, and a backup of
  %LOCALAPPDATA%\Ansa\alpha before you start. Alpha can lose settings.
- The installer or portable zip from the release page, or a build from source —
  and knowing which commit or tag it is.
- Filing defects as GitHub issues rather than describing them in chat.
- One daily log line per workflow, using docs/alpha/dogfood-log-template.md.

What it does not get you
- A different build, a private roadmap, or a shortcut on feature requests.
- Any promise that what you report gets fixed.

Ask for the Beta Tester role in #help and say which Windows build you are on.
The role is removed and the invite revoked when the cohort closes; your issues
stay open.
```

## 4. Beta cohort closing

```text
Beta cohort <n> closed — <date>

<n> testers, <n> days, <n> issues filed, <n> fixed, <n> open.
<One honest sentence about what the cohort found that automated tests did not.>

The Beta Tester role and the cohort invite are removed today. Every issue filed
stays open and is triaged on GitHub; nothing was deleted.

Thanks to everyone who ran an alpha build as their daily launcher. The next cohort
opens with the next alpha.
```

## 5. Security advisory

Use **only** after the advisory is published on GitHub. No details, no exploit
description, no affected-configuration discussion in chat.

```text
Security advisory published — <date>

An advisory affecting <product component, e.g. "the clipboard preview"> is up:
https://github.com/ansalabs/ansa/security/advisories

If you are running a build older than <commit or tag>, update when you can.
No workaround is being published in chat; the advisory is the single source of
truth and will be updated there.

Please do not test, demonstrate, or discuss the details in this server. Report
anything new privately through the same page.
```

Why so bare: an advisory announcement is read by people who want to exploit it as
well as people who want to patch. The channel's job is to point at the advisory,
not to summarise it.

## 6. Breaking change or withdrawal

```text
Change in 0.1.0-alpha.<n>: <what changed>

<What stops working, and for whom. Be specific: "quicklinks with required
arguments are no longer offered in the launcher" is better than "quicklink
behaviour changed".>

If you rely on <the old behaviour>: <the documented alternative, or "there is no
replacement yet" — say so rather than inventing a workaround.>

Reason: <one sentence, with a link to the issue or ADR that decided it.>

Release notes: https://github.com/ansalabs/ansa/releases
```

If there is no replacement, say there is no replacement. An invented workaround
becomes a support thread you have to answer for weeks.

## 7. Project status / slowdown

```text
Project status — <date>

<What is happening: e.g. "maintenance is slower for the next month", "the alpha
is paused pending the accessibility gate".>

What this means for you
- Issues are still read, but triage is slower than usual.
- <anything that stops entirely, said plainly>

What is not changing
- The repository, the licence (Apache-2.0) and the release notes stay where they
  are.

<One sentence on when there will be an update, or "there is no date yet".>
```

The rule for this template: predict the question someone will ask and answer it in
the second section. "Are issues still read?" is always the first question.

## 8. Server or channel change

```text
Channel change — <date>

<What changed: a channel added, merged, archived, or a permission changed.>

Why: <one sentence. "Two support channels meant neither got answered" is a reason;
"cleanup" is not.>

Where things go now
- <question type> → <channel>

Nothing was deleted: <the old channel is archived / the messages are still
readable>.
```

## 9. Server opening (first message, when the server actually exists)

```text
Ansa is on Discord — <date>

This server is for conversation and quick help with Ansa, the free open-source
local-first launcher for Windows. It is not the support desk and it is not the
tracker.

Where things live
- Bugs and feature requests: https://github.com/ansalabs/ansa/issues
- Private security reports: https://github.com/ansalabs/ansa/security/advisories
- Releases: https://github.com/ansalabs/ansa/releases
- Quick help: #help
- Everything else: #general

Read #rules before posting; acceptance is required to talk. Start in #welcome if
you have not installed anything yet.

Ansa is alpha (0.1.0-alpha.1, Windows 11 x64, unsigned installer) and maintained
by unpaid contributors. No SLA, no paid support, no promises about dates.
```

Do not include an invite link in this message. It is posted inside the server; the
invite is distributed per cohort (see `DISCORD_SETUP.md` §8.2).

## 10. When Discord is the wrong channel

Not every event belongs here. Post on GitHub only, and say nothing in Discord, for:

- Dependency bumps, refactors, CI changes, internal renames.
- A bug that only one person can reproduce (that is a thread, then an issue).
- Anything under embargo: an unfixed vulnerability, a contributor dispute, a
  licensing question.
- Speculation about features. "We are thinking about extension support" is a
  roadmap commitment the moment it is posted, whatever the wording.

## 11. If the webhook fails

The release announcement still has to happen. In order:

1. Post template 1 by hand in `#announcements`. Do not wait for the workflow.
2. Note the failure in `#staff` with the run link, and fix it out of band.
3. Do not mention the failure in `#announcements`. Nobody needs to know the
   plumbing broke, and it invites "is the release broken too?".
