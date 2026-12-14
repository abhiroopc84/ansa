# Ansa documentation

Start where you are:

| If you want to… | Read |
|---|---|
| Install it and use it | [GETTING_STARTED.md](GETTING_STARTED.md) → [INSTALLATION.md](INSTALLATION.md) → [USER_GUIDE.md](USER_GUIDE.md) |
| Fix something that is broken | [TROUBLESHOOTING.md](TROUBLESHOOTING.md) |
| Understand a decision or a surprise | [FAQ.md](FAQ.md) |
| Know what is *not* there | [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) |
| Judge whether it is ready | [PRODUCTION_READINESS.md](PRODUCTION_READINESS.md) and [../LAUNCH_READINESS.md](../LAUNCH_READINESS.md) |
| Build, test or package it | [BUILDING.md](BUILDING.md) → [DEVELOPMENT.md](DEVELOPMENT.md) → [RELEASING.md](RELEASING.md) |
| Understand the design | [ARCHITECTURE.md](ARCHITECTURE.md) |
| See the measurements | [PERFORMANCE.md](PERFORMANCE.md) |
| Check what this build verified | [VALIDATION.md](VALIDATION.md) |

## Product documentation

- [GETTING_STARTED.md](GETTING_STARTED.md) — five minutes from install to first launch
- [INSTALLATION.md](INSTALLATION.md) — installer, portable, silent install, upgrade, uninstall, file locations
- [USER_GUIDE.md](USER_GUIDE.md) — every surface, shortcut and setting
- [FAQ.md](FAQ.md) — the questions that keep coming back
- [TROUBLESHOOTING.md](TROUBLESHOOTING.md) — symptom-first fixes
- [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) — the public, curated list of gaps

## Engineering documentation

- [ARCHITECTURE.md](ARCHITECTURE.md) — crate map, invariants, request path, trust boundaries
- [BUILDING.md](BUILDING.md) — toolchain, release build, packaging, cross-target checks
- [DEVELOPMENT.md](DEVELOPMENT.md) — setup, tests, tooling, debugging
- [RELEASING.md](RELEASING.md) — versioning, tag workflow, signing, rollback, channels
- [PERFORMANCE.md](PERFORMANCE.md) — measured startup, idle cost, size and ranking latency
- [VALIDATION.md](VALIDATION.md) — the exact checks run for the current version
- [PRODUCTION_READINESS.md](PRODUCTION_READINESS.md) — the audit: findings, status, evidence, gates

## Reference and history

- [alpha/](alpha/) — the alpha scope, per-phase implementation records and dogfood logs
- [adr/](adr/) — architecture decision records (foundation, reuse evaluation, accessibility investigation)
- [build/](build/) — toolchain pin, CI contract, dependency inventory (markdown + SPDX), Linux/WSL notes
- [reviews/](reviews/) — independent review records and dispositions
- [reference/](reference/) — the scenario ledger and its validator
- [ranking/](ranking/) — ranking policy, baseline and tuning disposition
- [platform-parity.md](platform-parity.md) — what is verified per platform, per capability
- [implementation-status.md](implementation-status.md) — slice-by-slice status with test counts
- [launcher-home.md](launcher-home.md) — home model, compact mode and native resize design
- [setup-and-installer.md](setup-and-installer.md) — the shared installer/first-run design language and its verification
- [framework-gate.md](framework-gate.md) — the blocking framework/accessibility gate

Launch and community material lives at the repository root, outside `docs/`:

- [`marketing/`](../marketing/README.md) — positioning, brand rules, launch plan, 30-day content
  calendar, and per-platform copy (Product Hunt, X, Hacker News, Reddit, LinkedIn, Peerlist, YouTube)
- [`community/`](../community/DISCORD_SETUP.md) — the Discord runbook: channel layout, roles,
  onboarding, AutoMod, moderation and announcement templates. **The server does not exist yet.**

Validation records from earlier dates (`validation-*.md`, `foundation-*.md`,
`ci-follow-up-*.md`) are kept as written. They describe the repository at that
commit; they are not claims about the current build.
