# Moderation guidelines

For `Maintainer`, `Moderator` and `Triager` roles in the Ansa Discord server
(described in `DISCORD_SETUP.md`). Rules themselves are in
`COMMUNITY_GUIDELINES.md`; this file is how they are applied.

**Status:** the server does not exist yet. This is the policy the first moderators
agree to before the first invite is created.

---

## 1. Who moderates, and what that does not cover

| Role | Can do | Cannot do |
| --- | --- | --- |
| `Triager` | Greet, ask for a reproduction, move a conversation into a thread, delete obvious spam, close stale threads | Timeout, kick, ban, or edit anyone's message |
| `Moderator` | Everything a triager can, plus timeout, kick, ban, nickname changes, and read the audit log | Change roles, change server settings, create webhooks, close GitHub issues |
| `Maintainer` | Everything, plus roles, channels, webhooks, integrations, and the GitHub repository | — |

Two boundaries that get confused:

- **Discord moderation is not project governance.** A moderator can remove someone
  from chat; they cannot close an issue, reject a pull request, or speak for the
  project's direction. Decisions happen on GitHub, with a written reason.
- **GitHub moderation is separate.** Blocking someone on GitHub is a maintainer
  action taken on GitHub, and it is announced to nobody. If a person is removed
  from Discord for behaviour that also affects the repository, say so in the
  issue thread without repeating the details.

## 2. Principles

1. **Act on behaviour, not identity.** A rude message from a long-time contributor
   is the same violation as one from a new account.
2. **Least action that resolves it.** Delete the message, not the person. Timeout
   before kick, kick before ban. Every step up is harder to undo and harder to
   justify later.
3. **Correct in public, warn in private.** A short public "moved to #help" is
   fine. Anything involving a person's conduct goes to a DM, because a public
   scolding creates an audience and an obligation to defend face.
4. **Do not argue in the channel.** One sentence of decision, then take it to DMs
   or to `#staff`. A moderation argument in public is a second incident.
5. **Write it down at the time.** Every action gets a `#mod-log` entry with the
   message link. Memory is not evidence, and appeals arrive weeks later.
6. **You may be wrong.** Reversing your own action quickly costs a little
   authority; defending a bad action costs all of it.

## 3. Escalation ladder

| Level | Action | Applied to | Where it is recorded |
| --- | --- | --- | --- |
| 0 | Nudge: answer the question, mention the right channel | Anyone, any time | Nowhere |
| 1 | Delete or edit the message, then a DM explaining the rule | First minor offence | `#mod-log`, one line |
| 2 | Formal warning by DM, with the rule number | Repeat, or a deliberate minor offence | `#mod-log` |
| 3 | Timeout: 10 minutes → 1 hour → 24 hours | Continuing after a warning, or a heated exchange that needs to cool | `#mod-log`, with duration |
| 4 | Kick | Timeout ignored, or an account that exists only to disrupt | `#mod-log` |
| 5 | Ban | Threats, hate speech, sexual content involving minors, doxxing, ban evasion, sustained spam | `#mod-log` + `#staff` note |
| 6 | Report to Discord Trust & Safety | Credible threats of violence, CSAM, coordinated raids, account compromise | Discord's report form; note in `#staff` only |

Discord caps timeouts at 28 days. Do not use the maximum: a 28-day timeout is a ban
with extra steps and no appeal path, which is why level 5 exists.

### How this maps onto `CODE_OF_CONDUCT.md`

The repository's Code of Conduct (Contributor Covenant 2.1) is the binding document
for conduct, and its enforcement ladder uses four named steps. The Discord levels
above are how those steps are carried out here:

| Code of Conduct step | Discord implementation |
| --- | --- |
| **Correction** — private written warning, clarity about the violation | Level 1: message removed, DM sent |
| **Warning** — warning with consequences for continued behaviour | Level 2: formal warning by DM, logged |
| **Temporary ban** — no interaction for a specified period | Levels 3 and 4: timeout, then kick |
| **Permanent ban** — no public interaction, permanently | Level 5: ban |

Write the Code of Conduct step in the `#mod-log` entry alongside the Discord
action. A decision that cannot be named in the repository's vocabulary is probably
not a decision the project would defend.

### Offence → response

| Situation | First | Second | Third |
| --- | --- | --- | --- |
| Off-topic in `#general` | Move to the right channel (level 0) | Nudge | Level 1 |
| Support request posted as a bug claim | Ask for an issue, with the template link | Level 1 | Level 2 |
| Hostile to another member | Delete + DM (level 1) | Timeout 1 hour | Timeout 24 hours |
| Slurs, hate speech | Delete + timeout 24 hours (level 3) | Ban | — |
| Spam or advertising | Delete + ban (level 5) | — | — |
| Invite link posted | Delete, DM the rule (level 1) | Timeout 10 minutes | Level 3 |
| Posted an API key or token | Delete immediately, tell them to rotate it, no punishment | — | — |
| "When will this be fixed?" pressure | Answer once, point at GitHub (level 0) | Level 1 if it continues | Level 2 |
| Criticism of Ansa | Nothing | Nothing | Nothing |

That last row is the important one. Criticism of the software, the alpha's gaps,
the maintainers' priorities or the code quality is allowed and expected. The rules
constrain conduct, not opinion. A moderator who removes criticism has created a
bigger problem than the criticism.

## 4. Evidence and the log

Every action above level 0 gets one line in `#mod-log`:

```text
<date time UTC> | <action> | <target> | <rule> | <message link> | <moderator>
2026-12-14 09:12 UTC | timeout 1h | @example | rule 1 | https://discord.com/channels/… | @mod
```

- Use Discord's built-in reason field where it exists (kick/ban dialogs). The
  audit log keeps it, and the audit log outlives the message.
- The message link is the evidence. **Copy the link before deleting the message** —
  a deleted message cannot be linked, and Discord's audit log records the deletion
  but not the content.
- Screenshots: only when the message is already gone or the evidence is a profile
  or an avatar. Store them in `#mod-log`, not in `#staff`, so the record is in one
  place.
- **Redact in the log.** A log entry never contains a pasted token, a home
  directory path, or a person's real name from a screenshot. Write "posted a GitHub
  token (deleted, user advised to rotate)" instead of the token.
- Retention: 90 days, then the entries are deleted. Long retention turns a
  volunteer server into a personal-data archive with obligations nobody agreed to.
- Never quote a DM in a public channel. Summarise it, if it must be referenced at
  all.

## 5. Appeals

- Anyone can appeal any action by DMing a moderator or a maintainer, or by opening
  an issue on GitHub if they cannot reach one. Both routes exist because a person
  who was just removed from chat may not be able to DM the person who removed them.
- Conduct complaints that arrive through the repository's private reporting
  (Advisories, title starting `Code of Conduct`) are handled by the maintainers
  named there, and the Discord moderators implement the outcome. Do not run a
  parallel investigation in `#staff` for the same complaint.
- **A different person reviews the appeal.** If the team is one maintainer, that
  person waits 24 hours and re-reads the evidence before deciding — the delay is
  the substitute for a second reviewer.
- Outcomes: upheld, reduced, or reversed. All three are recorded in `#mod-log`, and
  a reversal includes an apology to the person. An appeal process that never
  reverses anything is not a process.
- Bans for threats, hate speech or sexual content involving minors are not
  appealable within the server. The route is Discord Trust & Safety.

## 6. Specific situations

**Compromised account.** A long-standing member suddenly posting links or scams is
usually a stolen account, not a person. Timeout first, then DM through a channel
the account owner can still see (a DM may be read by the attacker — ask a question
only the owner can answer). Ban only if the timeout is evaded.

**Raid.** Follow the five-step sequence in `DISCORD_SETUP.md` §8.2. Log every ban
with the reason `raid`; do not announce the raid with `@everyone`.

**Credible threat of violence.** Preserve the message link and a screenshot, report
to Discord Trust & Safety, and in `#staff` decide whether to contact local
authorities. Do not attempt to identify the person, and do not debate it publicly.

**Self-harm or crisis.** Respond as a person first, with a short message and a
pointer to local emergency services. Do not role-play a counsellor, do not promise
confidentiality the server cannot provide, and do not leave the message in a public
channel overnight without a decision.

**Minors.** The floor is 13 (Discord's). If someone states they are younger, remove
them politely and privately; do not interrogate them, and do not discuss it in the
channel.

**Legal threats or DMCA.** Do not engage. Acknowledge receipt, say a maintainer
will reply, and escalate to the repository (where a licence and a history exist).
Never admit or deny liability in chat.

**Someone is wrong about the software.** Correct it with the documentation link.
Being repeatedly wrong is not a rule violation.

## 7. Times and coverage

- No on-call rota. Moderation happens when someone is present. The rules and
  AutoMod are the coverage; humans are the exception path.
- An action that can wait until morning should wait until morning. The exceptions
  are the level 5 categories — threats, hate speech, sexual content involving
  minors, doxxing — which are removed on sight by whoever sees them.
- If you will be away for more than a week, say so in `#staff`. A role held by an
  absent person is a permission nobody audits.
- A moderator inactive for 60 days loses the role. It is re-grantable; it is not a
  comment on the person.

## 8. What not to do

1. **Do not use `Administrator`.** It bypasses every override, hides which
   permission was used, and makes the audit log unreadable at exactly the moment
   you need it.
2. **Do not delete a message without copying its link first.** You lose the
   evidence and the ability to explain the action.
3. **Do not moderate in anger.** If a message made you angry, wait ten minutes or
   hand it to someone else. Angry moderation is the most common source of appeals
   that get reversed.
4. **Do not argue the case in the channel.** Decide, state it in one sentence, move
   to DMs.
5. **Do not publish DMs, screenshots of DMs, or someone's real name.** Not in
   `#general`, not in `#staff`, not "as an example".
6. **Do not ban for criticism, sarcasm, or being difficult.** Only conduct in the
   rules.
7. **Do not punish someone for reporting a security issue**, including one they
   reported clumsily or publicly first. Move it to Advisories and thank them.
8. **Do not ask for logs, config files or screenshots that contain secrets.** If a
   reporter offers one, tell them what to redact. A moderator requesting a token is
   how a token leaks.
9. **Do not use `@everyone` to scold, warn, or announce a raid.** It punishes the
   whole server for one person's behaviour and multiplies the noise.
10. **Do not act on an anonymous report without evidence.** "Someone was creepy in
    DMs" is a reason to ask for a screenshot, not a reason to ban.
11. **Do not chase a banned person into other servers or their DMs.** Ban evasion
    inside this server is a ban; anything outside it is Discord's problem.
12. **Do not promise outcomes.** "You will be unbanned tomorrow", "we will fix it
    this week" — both are promises a volunteer team cannot keep.
13. **Do not grant a staff role as a favour or as a reward for contributions.** The
    role list is the permission model; every addition is a standing grant nobody
    re-reads.
14. **Do not debug a security report in public**, even to be helpful. Confirm
    receipt, move it to Advisories, say nothing about the details.

## 9. Handover

When a moderator steps down or a maintainer changes:

- Move their Discord role removal into the same week as their repository access
  change. Access that outlives the role is the classic audit failure.
- Post a short note in `#staff`: who is leaving, who now holds the role, and any
  open case that needs a decision. Do not name the people involved in a case.
- Rotate the `#releases` webhook if the departing person created it, and revoke any
  invite they made.
- Leave the `#mod-log` entries in place. They are the only history the next
  moderator has.
