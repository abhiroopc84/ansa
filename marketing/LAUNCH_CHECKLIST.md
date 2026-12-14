# Launch checklist

Ordered gates. Nothing in `marketing/` ships before the gate above it is closed.
Tick with a date and an initial, not a bare check.

## Gate 1 — The build is real

- [ ] `0.1.0-alpha.1` tagged and released on GitHub with the per-user installer
      and the portable ZIP attached.
- [ ] SHA256 checksums published alongside both artifacts.
- [ ] Installed on a clean Windows 11 x64 profile with no administrator rights.
- [ ] First run reaches onboarding, Ctrl+Space registers, a search returns, an app
      launches.
- [ ] Uninstall, then reinstall: `%LOCALAPPDATA%\Ansa` survives and settings are
      still there.
- [ ] Portable ZIP unpacked to a fresh directory and run from there.
- [ ] SmartScreen warning observed and photographed, so the copy describes the
      real dialog rather than a guess.

## Gate 2 — The words are true

- [ ] `docs/alpha/known-limitations.md` current as of the tag.
- [ ] Installer's documentation link resolves. (`installer/README-FIRST.txt`
      points at `docs/KNOWN_LIMITATIONS.md`; the file in the tree is
      `docs/alpha/known-limitations.md`.)
- [ ] Release notes open with: alpha, Windows 11 x64 only, unsigned, no
      auto-update, no telemetry, no extension runtime.
- [ ] Every claim in [PRODUCT_POSITIONING.md](PRODUCT_POSITIONING.md) traced to
      `README.md` or `docs/alpha/`. No number in any asset that is not in the
      repository.
- [ ] No banned word from [BRAND_GUIDELINES.md](BRAND_GUIDELINES.md) survives a
      read-through of every file.
- [ ] No sentence implies extensions, file search, sync, agent execution,
      accessibility conformance or Raycast compatibility.
- [ ] No asset claims a social account, Discord or Product Hunt listing exists.

## Gate 3 — The assets are usable

- [ ] Five cleared screenshots present and captioned:
      `docs/alpha/screenshots/search/search-mixed.png`,
      `docs/alpha/screenshots/collections/scripts-populated.png`,
      `docs/alpha/screenshots/collections/snippets-populated.png`,
      `docs/alpha/screenshots/window-management/window-actions.png`,
      `docs/alpha/screenshots/linux-wsl/04-clipboard-history.png`.
- [ ] Logo exports checked: `assets/branding/ansa-icon.svg`, `ansa-1024.png`,
      `ansa.ico`.
- [ ] Product Hunt gallery exported at the size the submission form asks for at
      the time of submission — read the form, do not trust a remembered spec.
- [ ] Open Graph / social preview image exists for the repo and the Pages site
      (if Pages is enabled).
- [ ] Alt text written for every image, describing what is visible.

## Gate 4 — The channels exist

- [ ] HN account usable, has commented before launch day (not required by HN, but
      a brand-new account posting a project reads badly).
- [ ] Product Hunt maker account created; profile has a real name and photo.
- [ ] Reddit account meets each target subreddit's age/karma requirement; rules
      checked and recorded per subreddit in [reddit/PLAN.md](reddit/PLAN.md).
- [ ] X account created, bio and header set from [x/PROFILE.md](x/PROFILE.md).
- [ ] Bluesky / Mastodon / LinkedIn / Peerlist accounts created or explicitly
      skipped and noted.
- [ ] Discord: not created unless there is a support load that needs it. A dead
      server is worse than no server.
- [ ] GitHub Pages: enabled or explicitly deferred. `ansalabs.github.io/ansa/`
      does not resolve yet; do not link it.

## Gate 5 — Launch day

- [ ] Release live and all links resolve from a logged-out browser.
- [ ] HN post submitted at the intended time; text pasted from
      [hacker-news/SHOW_HN.md](hacker-news/SHOW_HN.md) unedited.
- [ ] X thread posted from [x/LAUNCH_THREAD.md](x/LAUNCH_THREAD.md), with
      screenshots attached from the cleared set.
- [ ] Product Hunt scheduled for the following day, not the same day.
- [ ] Notification windows open, phone away, first six hours reserved for replies.
- [ ] No one is asked to upvote anything.

## Gate 6 — Post-launch

- [ ] Every comment on HN and PH answered or explicitly acknowledged.
- [ ] Issues triaged with labels within 48 hours.
- [ ] Recurring questions folded back into [FAQ.md](FAQ.md) and `README.md`.
- [ ] One follow-up post per channel at most, factual, no numbers.
- [ ] Day-30 summary written with what was reported and what changed — and no
      reach claims.
