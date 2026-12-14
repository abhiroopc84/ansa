# LinkedIn posts

Account does not exist yet. Two posts, two weeks apart at most, no hashtag walls.
LinkedIn rewards a story about a decision, not a feature list — but the numbers
still have to be real, and here almost none are, so the posts are about choices
and limits.

Disclose authorship: "I built" in the first two lines.

---

## Post 1 — launch (D3)

I shipped a desktop app this week, which is a strange thing to do in public when
it is an alpha and half the interesting parts are unfinished.

Ansa is a keyboard launcher for Windows 11. Ctrl+Space, type, Enter. It finds and
launches applications, does offline arithmetic with units, searches emoji, keeps a
clipboard history, stores snippets and scripts, and moves windows around.

Three decisions shaped it:

**No webview.** Rust core, Rust GPUI interface. The bet is that a launcher should
be native, and that a native interface over a separable core is testable without a
renderer. The cost is that GPUI is young and its accessibility support is not
finished. That is written down as an open gate, not hidden in a roadmap.

**No account, and nothing to sign into.** No telemetry, no analytics, no crash
reporting. One outbound request exists — preview metadata for a link you copied,
public hosts only, no credentials. That is the whole list, and it is short enough
to verify.

**Explicit failure.** Actions go through a typed registry; consequential ones need
confirmation. When Windows refuses to activate another window, the app reports
"Denied" or "Unverified" rather than "done". Nobody enjoys writing that status
line. It is the reason the rest of the status lines can be trusted.

What it does not do: no extensions, no file search, no sync, no auto-update, no
macOS or Linux build. It is unsigned, so Windows will warn on first install. It is
Windows 11 x64 only.

Apache-2.0, free, source here: https://github.com/ansalabs/ansa

If you install it and something breaks, the artifact I want is what you typed and
what the status line said.

---

## Post 2 — the engineering post (D10 or later)

The least glamorous part of building a launcher is deciding what "best match"
means, and then defending it in public.

Ansa ranks in four tiers: exact, prefix, token, fuzzy. Deterministic, over stable
identities, so the same query gives the same order twice in a row. No model, no
personalisation that quietly reorders results between sessions.

Then there is the corpus. There is a golden relevance corpus in the repository with
a held-out split; the held-out top-1 is 0.897. That number is one measurement on
one corpus, from one build. It is not a benchmark against other launchers, and it
does not tell you whether your query for "term" opens Terminal or your notes app.

What it does tell you is that when a specific ordering is wrong, there is a case to
point at. That is the difference between a ranking you can argue with and a ranking
you can only complain about.

The other half of the same problem is admitting uncertainty in the action layer.
Windows can deny window activation. A packaged app can be launched but not switched
to. So the launcher has three outcomes, not two: done, denied, unverified. It never
retries an uncertain effect, because retrying a consequential action is how you get
two of them.

Still an alpha, still Windows 11 x64 only, still unsigned.
https://github.com/ansalabs/ansa

---

## Rules

- No engagement bait ("Agree?"), no "thoughts?", no poll.
- Two or three hashtags maximum, and only if they are accurate
  (`#rustlang`, `#opensource`, `#windows`).
- Do not tag people who did not ask to be tagged.
- Do not claim traction, hiring, funding or a team. There is none of that in the
  copy and there should not be.
- If someone from a company asks about fleet deployment, the answer is that it is
  an unsigned per-user alpha and not supported for managed environments.
