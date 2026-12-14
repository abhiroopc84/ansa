# Ansa community guidelines

Copy-paste source for the public surfaces: `#welcome`, `#rules`, Rules Screening,
and the two GitHub issue templates linked from `#help`. Discord's wording
(category, channel, role, Rules Screening, AutoMod) refers to the server described
in `DISCORD_SETUP.md`.

**Status:** these texts are ready to publish; the server itself does not exist yet.
Do not paste a placeholder such as `<invite>` anywhere public — if a value is not
known, delete that line instead of leaving a bracket.

---

## 1. `#welcome` — ready to paste

```text
Ansa — a free, open-source, local-first keyboard launcher for Windows.

Summon it with Ctrl+Space, type, press Enter. No account, no webview, no
telemetry, no cloud calls. Rust core, GPUI interface, Apache-2.0.

Current build: 0.1.0-alpha.1 — Windows 11 x64 only. Alpha means it is
incomplete on purpose: see the known limitations before you install.

    Source and downloads   https://github.com/ansalabs/ansa
    Releases               https://github.com/ansalabs/ansa/releases
    Install / upgrade      https://github.com/ansalabs/ansa/tree/main/docs
    Bugs / feature ideas   https://github.com/ansalabs/ansa/issues
    Security reports       https://github.com/ansalabs/ansa/security/advisories
    Code of Conduct        https://github.com/ansalabs/ansa/blob/main/CODE_OF_CONDUCT.md

Where to go
    #rules        the short version, ten lines
    #help         "it will not launch", "my hotkey is taken", install problems
    #general      everything else about Ansa
    #development  building from source, pull requests, architecture
    #announcements  releases and project status

Before you ask for help: read docs/alpha/known-limitations.md in the repository.
Most alpha surprises are already listed there, with the reason.

The installer is per-user and unsigned, so Windows SmartScreen will warn on first
run. Verify the download against SHA256SUMS.txt on the release page; there is no
auto-update, so a fix reaches you only when you install the next build.

Ansa is maintained by unpaid contributors. There is no company behind it, no paid
support and no promise of a fix by any date. Answers arrive when someone is awake
and knows the answer — that is the whole support model.
```

---

## 2. `#rules` — ten rules, ready to paste

```text
1. Be decent. No harassment, hate speech, or personal attacks.
2. Stay on topic. Support questions go in #help, not #general.
3. Bugs and feature requests belong on GitHub Issues, not in chat.
4. Never post secrets or private data.
5. Report vulnerabilities privately. Never in a public channel.
6. No impersonation. You do not speak for Ansa.
7. No spam, advertising, invite links, or unsolicited DMs.
8. No piracy. No cracks, license keys, or reposted paid assets.
9. No demands. This is volunteer work, alpha software, and no one owes you a fix.
10. You must be 13 or older and follow Discord's Terms of Service.
```

### Why each rule exists

Short reasons, for the moderators — do not paste this half into Discord.

| # | Rule | Reason it is on the list |
| --- | --- | --- |
| 1 | Be decent | The baseline. Everything else is a special case of this one. |
| 2 | Stay on topic | `#help` is the only channel a newcomer can scan for their problem; it stops working if questions scatter. |
| 3 | Bugs on GitHub | Chat scrolls, is unsearchable and has no state. An issue can be reproduced, labelled, linked to a commit and closed. |
| 4 | No secrets or private data | This is `SECURITY.md`'s rule, not a preference: queries, clipboard contents, credentials, private paths and memory dumps must not be published. A screenshot of the launcher shows your file names and your clipboard history. |
| 5 | Private vulnerability reports | A public report is a working exploit broadcast to everyone running an unreviewed alpha. GitHub Security Advisories give the reporter a private channel. |
| 6 | No impersonation | There is no company and no support desk. "Ansa official support" is the shape of a scam, and the only defence is that the real maintainers never use that phrasing. |
| 7 | No spam or invites | Every server in this category is a target for drive-by advertising; the rule makes removal uncontroversial. |
| 8 | No piracy | Ansa is Apache-2.0 and free. Support requests for cracked copies of anything else are out of scope and attract legal risk to the project. |
| 9 | No demands | With no SLA, an unmanaged expectation becomes a public argument. Stating it once, up front, prevents most of them. |
| 10 | 13+ and Discord ToS | Discord's own floor. Enforcing it is not optional. |

### Rules Screening variant (short lines)

Rules Screening renders each rule as a short block, so use this compressed form
there and keep rule 1's full text in `#rules`:

```text
1. Be decent to people.
2. Support questions in #help.
3. Bugs go to GitHub Issues.
4. No secrets, clipboard contents, private paths or memory dumps.
5. Security issues: GitHub Security Advisories only, never here.
6. Don't impersonate maintainers.
7. No spam, ads, invite links or unsolicited DMs.
8. No piracy or license-key sharing.
9. No demands or deadlines; this is volunteer-maintained alpha software.
10. 13+ and Discord's Terms of Service apply.
```

The binding document is the repository's `CODE_OF_CONDUCT.md` (Contributor
Covenant 2.1), whose enforcement ladder uses the terms *correction, warning,
temporary ban, permanent ban*. These ten rules are its Discord expression, not a
separate standard. Conduct reports can go to a moderator by DM **or** to the
private channel named in the Code of Conduct; the repository document is the one
that governs what happens next.

---

## 3. How support actually works

- **Channels of record.** Bugs and feature requests: GitHub Issues. Private
  vulnerabilities: GitHub Security Advisories. Releases: GitHub Releases.
  Discord is conversation and quick help; it is never the only place a fact lives.
  `SUPPORT.md` in the repository is the index of which question goes where, and it
  is kept in sync with the channel list above.
- **Expectation setting.** No guaranteed response time, no guaranteed fix, no
  private support. A maintainer may answer in ten minutes or in three days.
- **Escalation inside Discord.** If a thread in `#help` goes quiet, reply in the
  same thread rather than opening a new one, and say what you already tried. If it
  turns out to be a real defect, the outcome is an issue, not a longer thread.
- **What maintainers will not do.** Debug a modified build, troubleshoot a
  third-party launcher, or answer "when is the next release". The roadmap is on
  GitHub.
- **Language.** Write in English in shared channels; moderation cannot work
  otherwise. Threads in another language are fine when a maintainer who speaks it
  is present, but the issue you file should be in English.

### The pinned `#help` note

```text
Read this before posting.

Ansa is alpha: 0.1.0-alpha.1, Windows 11 x64 only. The installer is per-user and
unsigned, so SmartScreen warns on first run; verify the download against
SHA256SUMS.txt on the release page. There is no auto-update and no crash reporter.

Read these before opening a thread
    docs/INSTALLATION.md               install, portable use, upgrade, uninstall
    docs/USER_GUIDE.md                 shortcuts and features
    docs/alpha/known-limitations.md    what is deliberately unfinished
    SUPPORT.md                         which question goes where

Never paste: API keys or tokens, clipboard contents, full file paths containing
your name, or memory dumps. Redact screenshots before uploading them. The
launcher shows your recent files and clipboard entries; a full-window screenshot
usually leaks both.

If it is a defect, open an issue:
https://github.com/ansalabs/ansa/issues
```

---

## 4. Bug report template

Post as a GitHub issue (or as the text of a `#help` thread, then move it to an
issue). The bracketed prompts are part of the template; delete them when filling
it in.

````markdown
### What happened

<!-- One or two sentences. What did you do, and what did Ansa do instead? -->

### Expected

<!-- What you expected the same keystrokes to do. -->

### Steps to reproduce

1.
2.
3.

<!-- If it only happens sometimes, say how often: e.g. "3 of 10 tries". -->

### Version

- Ansa: 0.1.0-alpha.1 <!-- About Ansa, the release tag, or the installer filename
     (`ANSA-Setup-0.1.0-alpha.1-x64.exe`) -->
- Windows: <!-- run `winver` and give the build number, e.g. 26100.2314 -->
- Architecture: x64 (Ansa only ships x64 at alpha)
- How installed: <!-- per-user installer, portable zip, or a build of your own
     from a specific commit. "A build of my own" needs the commit. -->
- Window mode: <!-- compact or expanded, if the bug involves geometry -->

### Environment

- Display scaling (100% / 125% / 150% / mixed):
- Number of monitors:
- Input language / IME, if relevant:
- Anything unusual about the machine (VM, remote session, managed device):

### Does it survive a restart?

<!-- Close Ansa completely, reopen it, try again. Yes / no / different result. -->

### Log excerpt, if the status line showed a failure

```text
<!-- The relevant lines from %LOCALAPPDATA%\Ansa\alpha\logs\desktop.log, if the
     status line showed a failure. REDACT paths that contain your real name.
     Never attach the whole profile directory. -->
```

### Evidence

<!-- Screenshots or the exact status text. REDACT FIRST: no clipboard contents, no
     API keys, no paths containing your real name, no memory dumps. Describe the
     content of a dialog instead of screenshotting it if you are unsure. -->

### Already checked

- [ ] `docs/alpha/known-limitations.md` — this is not listed there
- [ ] Restarted Ansa
- [ ] Searched existing issues for the same symptom
````

Field notes for whoever reads it:

- *How installed* is the field most likely to be missing and most likely to
  matter: the installer, the portable zip and a local build of `main` can produce
  different bugs. The installer and the portable zip use the same data directory
  (`%LOCALAPPDATA%\Ansa\alpha`) unless it was set explicitly, which is worth
  asking about when settings behave oddly.
- *Windows build* is more useful than "Windows 11" — hotkey registration and
  focus behaviour change between builds.
- The "does it survive a restart" question separates a stuck state from a
  per-session bug, and takes the reporter ten seconds.
- Ask for a log *excerpt*, never the log file. It is a diagnostic surface, not a
  dataset, and it may contain paths the reporter did not think about.
- If the report includes a secret, do not quote it back. Ask for a rotated
  credential and continue from the redacted version.

---

## 5. Feature request template

Feature requests are welcome and mostly will not be built soon; saying that in the
template is kinder than saying it in a comment later.

````markdown
### The problem

<!-- What are you trying to do, and where does Ansa get in the way?
     Describe the workflow, not the feature. -->

### What you do today instead

<!-- Another tool, a script, more keystrokes. This is the baseline the idea has to
     beat. -->

### What you would like Ansa to do

<!-- One paragraph. Sketches welcome; a mock-up is not a commitment to build it. -->

### Scope check

- [ ] This is about the launcher itself, not a request for an extension runtime
- [ ] This does not require an account, cloud service or telemetry
- [ ] I understand alpha scope is set by the maintainers and this may be declined
      or deferred without a timeline
````

The three checkboxes are not gatekeeping. They encode the project's boundaries —
local-first, no account — so a request that violates them gets a clear answer
instead of silence.

---

## 6. Beta testing

Beta access is a role (`Beta Tester`), granted by a maintainer. It is not a reward
and it does not come with a different build: beta testers run the same
`0.1.0-alpha.1` artifact everyone else can download.

### Before you ask for the role

- You have a Windows 11 x64 machine you can afford to have break. Alpha can lose
  settings and data; back up `%LOCALAPPDATA%\Ansa\alpha` before a cohort starts.
- You can install from the release page (installer or portable zip) or build from
  source, and you know which commit or tag you are running.
- You will use it as a daily launcher for at least a week, not open it once.
- You are willing to file defects on GitHub instead of describing them in chat.

### Instructions, in order

1. Read `docs/INSTALLATION.md` and `docs/alpha/known-limitations.md` in the
   repository. Follow the install steps exactly and note your data directory: the
   installer and the portable zip both default to `%LOCALAPPDATA%\Ansa\alpha`, so
   "portable" does not by itself mean your settings live beside the binary.
2. Install the build or run the one a maintainer gave you, and record the commit or
   tag. If you cannot state the commit, you cannot file a useful report.
3. Summon with `Ctrl+Space` once and confirm it registered. If the hotkey is
   already taken, that is a finding, not a failure — report it with the shortcut
   that owns it.
4. Keep a daily log using `docs/alpha/dogfood-log-template.md`. One row per
   workflow, pass or fail, with the observed status text (`Launched`, `Switched`,
   `Denied`, `Unverified`, `Failed`, `NoTarget`).
5. File each defect as its own GitHub issue with the bug template, and mention
   `@<your-handle>` is not needed — the issue is enough. Put the issue link in
   your `#beta-testing` post so the thread and the tracker stay connected.
6. At the end of the week, post a summary in `#beta-testing`: days used, defects
   filed, defects still open, and whether you would keep using it. That last
   question is the one the project actually needs answered.
7. When the cohort closes, the role is removed and the invite is revoked. Your
   issues stay open; nothing you filed is deleted.

### What beta testers must not do

- Do not redistribute a build a maintainer gave you privately. The repository is
  public; a private build is usually private because it is broken.
- Do not post a defect that includes clipboard contents or private paths, even to
  demonstrate it. Describe it instead.
- Do not treat `#beta-testing` as a private support line. It is a shared channel
  with other testers, and issues still go to GitHub.

---

## 7. Privacy and data, in one paragraph

Ansa is local-first: no account, no telemetry, no cloud calls, and clipboard
history is stored locally and sealed with Windows DPAPI. That describes the
software, not this server. Discord is a third-party service with its own data
practices, and anything you post here — including screenshots of your launcher —
is stored by Discord and visible to everyone in the channel. Post accordingly, and
redact before you upload.
