# Launch readiness

The owner's single page. Everything else in the repository is referenced from
here. Written 2026-12-11 for version `0.1.0-alpha.1`, base commit `01e9b60` plus
the uncommitted alpha work in this tree.

**Verdict: READY FOR PRIVATE ALPHA. Not ready for public beta.**

Why: the product builds, installs, runs, uninstalls and keeps the user's data; the
documentation now describes what the code does; the release pipeline is real and
repeatable. Three release gates still fail — a clean-machine install, an
accessibility session, and an upgrade test — and the binaries are unsigned. None
of those is a code problem that this cycle could close alone.

---

## 1. Executive summary

Ansa went from "a Rust tree that builds on its author's machine" to "an
installable Windows alpha with a public-facing project". Specifically:

- a working per-user installer (`ANSA-Setup-0.1.0-alpha.1-x64.exe`, 6.25 MB) and a
  portable ZIP, both with checksums and an SPDX inventory;
- real executable metadata (icon + version resource read from one `VERSION` file);
- a tag-triggered release workflow that runs the tests, packages, attests and
  publishes, with an Authenticode hook that activates the moment a certificate
  exists;
- documentation a stranger can follow, from download through troubleshooting to
  contributing, with the limitations stated on the same page as the features;
- a landing page, brand assets and a launch kit written only from verified facts.

Nothing was published, no account was created, no money was spent, and no claim
was made that the running build cannot keep.

## 2. Initial versus final assessment

| | Initial | Final |
|---|---|---|
| Installable by a non-developer | no | yes (installer + portable) |
| Executable identity | none (no icon, no version) | `Ansa 0.1.0-alpha.1`, `Ansa contributors` |
| Version discipline | hard-coded string in About | one `VERSION`, CI-enforced, tag-matched |
| Release automation | none | `release.yml` + `package.ps1` + manifest + attestation |
| Public docs | author's notes | 13 pages + README product page |
| Governance files | README, LICENSE, SECURITY | + 8 root files, 4 GitHub templates, dependabot, CODEOWNERS |
| Asset kit | one 16 px glyph | SVG master, PNG ladder, ICO, social card |
| Landing page | none | `site/index.html` (self-contained, real screenshots) |
| Launch materials | none | 22 marketing files, 4 community files |
| Dependency inventory | stale (CI red) | regenerated, checked |
| Accessibility evidence | none | still none — now stated everywhere |

## 3. What was implemented

**Distribution and release engineering**

- `installer/ansa.iss` — Inno Setup 6 script: per-user (`PrivilegesRequired=lowest`),
  `%LOCALAPPDATA%\Programs\Ansa`, Start Menu entry, optional desktop shortcut and
  autostart, uninstaller that deliberately preserves `%LOCALAPPDATA%\Ansa\alpha`,
  stable `AppId` for in-place upgrades, x64-compatible architecture, Windows 10+
  minimum, licence and read-me pages.
- `installer/README-FIRST.txt` — plain-text first-run page for the installer.
- `scripts/release/package.ps1` — version check, inventory check, release build,
  executable metadata verification, staging, optional signing (before hashing),
  portable ZIP with forward-slash entries, SBOM copy, installer build with
  metadata verification, optional packaged smoke test, `SHA256SUMS.txt`,
  `release-manifest.json`.
- `scripts/release/version.py` (+ 10 tests) and `scripts/release/notes.py`.
- `.github/workflows/release.yml` — tag-gated, tests before packaging, attestation,
  release notes generated from `CHANGELOG.md`, explicit unsigned wording when no
  certificate is configured.
- `apps/desktop/build.rs` — icon + `VERSIONINFO` without adding a build dependency;
  degrades with a warning when the Windows SDK is absent, and packaging refuses
  that binary.
- `VERSION` at the repository root.

**Product surface**

- `About Ansa` rewritten: real version, repository/docs/issues/releases/privacy/
  licence/notices links, honest alpha boundary, no "foundation prototype" copy.
  Two tests pin it.
- Brand assets under `assets/branding/` (SVG masters, PNG ladder, 7-size ICO,
  1280×640 social card).
- `site/index.html` — static landing page: hero, features, real screenshots,
  keyboard reference, install steps, privacy, FAQ, footer with real links,
  responsive and keyboard-accessible, no JavaScript and no analytics.

**Documentation and governance**

- `README.md` rewritten as the product page; `docs/README.md` as the index.
- New: `GETTING_STARTED`, `INSTALLATION`, `USER_GUIDE`, `FAQ`, `TROUBLESHOOTING`,
  `KNOWN_LIMITATIONS`, `ARCHITECTURE`, `BUILDING`, `DEVELOPMENT`, `RELEASING`,
  `PERFORMANCE`, `VALIDATION`, `PRODUCTION_READINESS`.
- New root files: `CONTRIBUTING`, `CODE_OF_CONDUCT`, `SUPPORT`, `PRIVACY`,
  `ROADMAP`, `CHANGELOG`, `THIRD_PARTY_NOTICES`, `.editorconfig`.
- `.github`: bug/feature issue forms, config, PR template, `dependabot.yml`,
  `CODEOWNERS`.
- `SECURITY.md` rewritten around GitHub Security Advisories.
- `marketing/` (22 files) and `community/` (4 files) — drafts for the owner.

## 4. Files created and modified

Created (highlights; full list via `git status`):

```
VERSION  CHANGELOG.md  PRIVACY.md  CONTRIBUTING.md  CODE_OF_CONDUCT.md
SUPPORT.md  ROADMAP.md  THIRD_PARTY_NOTICES.md  .editorconfig  LAUNCH_READINESS.md
apps/desktop/build.rs
assets/branding/{ansa-icon.svg,ansa-social.svg,ansa.ico,ansa-{1024,512,256,128,64,32}.png,ansa-social-1280x640.png}
installer/{ansa.iss,README-FIRST.txt}
scripts/release/{package.ps1,version.py,notes.py,tests/test_version.py}
scripts/validate.ps1 (extended)   .github/workflows/release.yml
.github/{ISSUE_TEMPLATE/{bug_report.yml,feature_request.yml,config.yml},PULL_REQUEST_TEMPLATE.md,dependabot.yml,CODEOWNERS}
docs/{README,GETTING_STARTED,INSTALLATION,USER_GUIDE,FAQ,TROUBLESHOOTING,KNOWN_LIMITATIONS,
      ARCHITECTURE,BUILDING,DEVELOPMENT,RELEASING,PERFORMANCE,VALIDATION,PRODUCTION_READINESS}.md
site/{index.html,.nojekyll,assets/…}
marketing/… (22 files)   community/… (4 files)
```

Modified: `README.md`, `SECURITY.md`, `.gitignore`, `.github/workflows/ci.yml`
(version + release-tooling checks), `scripts/validate.ps1`, `Cargo.toml` (untouched
in the end — see note), `crates/ui-gpui/src/lib.rs` (version + About + tests),
`crates/ui-gpui/src/dispatch.rs` (About routing),
`docs/build/dependency-inventory.{md,spdx.json}` (regenerated).

Note: `[workspace.package] version` stays `0.1.0` on purpose — intra-workspace
path dependencies use caret requirements and Cargo rejects a prerelease for them.
The prerelease lives in `VERSION`, which drives every user-visible artifact.

## 5. Bugs fixed

1. Windows binaries shipped with no icon and no version resource (P0-2).
2. The stale dependency inventory made a blocking CI check fail (P0-3).
3. `SECURITY.md` denied the existence of a private disclosure channel (P0-7).
4. The About surface reported a false version and described a "foundation
   prototype" that no longer matched the product (P0-9).
5. `package.ps1`'s first installer attempt resolved `ISCC.exe` through a
   single-element array index, which silently produced the character `C` as the
   compiler path; the lookup is now explicit (found and fixed during the run).
6. The installer metadata check compared Inno's numeric version field with the
   prerelease string, so a good installer failed the gate; it now compares the
   numeric form and the product name (found and fixed during the run).
7. `build.rs` escaped `/` instead of `\` in the generated resource script, so
   `rc.exe` mangled the icon path (`\b`/`\1` escapes) and dropped the resource.
8. Documentation claimed storage files were `ansa.db`/`cache.db`/`blobs/`; the
   real layout is `ansa.sqlite`, `cache.sqlite`, `vault/`, `clipboard-history/`,
   `icons/`, `snapshots/`. Corrected in PRIVACY, INSTALLATION, USER_GUIDE,
   TROUBLESHOOTING and DEVELOPMENT after reading the running profile.
9. `GETTING_STARTED` originally showed calculator examples that the engine
   rejects (`15% of 240`) and one wrong result; every example is now real output
   of `ansa calc`.

10. The first-run setup leaked internal state names (`Welcome · not-started`,
    `Keyboard focus: 1 of 3`) and clipped its header at the default window width.
    Fixed: the panel now reads `Step 1 of 5` → step title → plain status lines, and
    the header says only `Esc closes`. Captures of all four visible steps are in
    `docs/alpha/screenshots/setup/`.

Found and **not** fixed (recorded so it is not lost): `ansa doctor` still prints
`clipboard capture: unsupported` and `window control: unsupported` even though the
desktop implements both — the `Platform` capability struct is stale and a test
pins the old answer. The product behaves correctly; the diagnostic line lies.
Tracked as P1-11 in [docs/PRODUCTION_READINESS.md](docs/PRODUCTION_READINESS.md).

## 6. Security improvements

- The private disclosure route is now real and documented (GitHub Security
  Advisories), with response expectations and a "not a vulnerability" list.
- `.gitignore` blocks `*.pfx`, `*.p12`, `*.snk` so signing material cannot be
  committed by accident.
- Signing runs before checksums, so a published hash describes the signed bytes;
  the script verifies `Get-AuthenticodeSignature` is `Valid` and records
  `signed: false` honestly in the release manifest when nothing is signed.
- Dependabot is configured with GPUI pinned, so a bot cannot silently change the
  renderer under the accessibility-critical code.
- `PRIVACY.md` states the DPAPI caveat (user-bound, not passphrase-bound) instead
  of implying encryption protects against malware in the same session.
- No secret was found in the repository during the sweep; the only token-shaped
  strings are redaction fixtures.

## 7. Performance measurements

All measured on this machine (i5-12450H, 15.6 GB, Intel UHD, Windows 11 26300),
release build, method and caveats in [docs/PERFORMANCE.md](docs/PERFORMANCE.md).

| Metric | Value |
|---|---|
| Startup (`--smoke-test`, 3 runs) | 1,106 / 1,021 / 2,061 ms |
| Idle working set | 60.5–61.2 MB (private 71.8–71.9 MB), 41–42 threads |
| Idle CPU | 3.44 % of one core (0.29 % of 12) |
| Ranking 10k corpus p50/p95/p99 | 2,294 / 2,634 / 2,916 µs |
| Shell path (providers + engine) p95 | 9,345 µs |
| Release exe / installer / portable ZIP | 14.9 MiB / 6.25 MiB / 6.39 MiB |

Not measured: summon latency on a running instance, end-to-end key-to-pixel
latency, cold-boot first launch, multi-hour leak behaviour, any comparison with
another launcher.

## 8. Test results

Executed in this tree, with the exact commands in [docs/VALIDATION.md](docs/VALIDATION.md):

- `cargo fmt --all -- --check` — clean
- `cargo clippy --workspace --all-targets --locked --offline -- -D warnings` — exit 0
- `cargo test --workspace --lib --bins --tests --locked --offline` — **976 passed,
  0 failed, 9 ignored**, 40 binaries, 1 m 12 s
- `cargo test --workspace --doc` — exit 0 (1 documented ignored doctest)
- native startup smoke (dev and installed binary) — exit 0
- `--interaction-smoke-test` — 102 stages, exit 0
- Python tooling suites (acceptance gate, dependency inventory, release versioning,
  build helpers) — OK; acceptance ledger reports `0/8` native profiles, honestly
- End-to-end package run: installer, ZIP, SBOM, checksums, manifest, metadata
  verification, then silent install → run → uninstall with data preserved

GitHub Actions was **not** executed in this session; the workflows are updated
locally and the first remote run is the proof.

## 9. Windows installation instructions

For a user:

1. Open <https://github.com/ansalabs/ansa/releases/latest>.
2. Download `ANSA-Setup-0.1.0-alpha.1-x64.exe`.
3. Verify: `Get-FileHash .\ANSA-Setup-0.1.0-alpha.1-x64.exe -Algorithm SHA256`
   against `SHA256SUMS.txt`.
4. Run it. SmartScreen may warn (unsigned): **More info → Run anyway**.
5. Press `Ctrl+Space`.

Full detail — silent install, portable mode, uninstall, data locations:
[docs/INSTALLATION.md](docs/INSTALLATION.md).

## 10. Production build commands

```powershell
rustup toolchain install 1.99.1 --component rustfmt clippy
cargo build --release --locked -p ansa-desktop

# or, the whole release package (installer required)
pwsh -File scripts/release/package.ps1 -RequireInstaller -SmokeTest -Offline

# gates
pwsh -File scripts/validate.ps1 -Offline
python scripts/release/version.py --check
python scripts/dependencies/inventory.py --check
```

## 11. Installer artifact location

Local build output is `dist/` (git-ignored):

```
dist/ANSA-Setup-0.1.0-alpha.1-x64.exe        6,508,384 bytes
dist/ANSA-0.1.0-alpha.1-x64-portable.zip     6,686,243 bytes
dist/ANSA-0.1.0-alpha.1-sbom.spdx.json       1,464,148 bytes
dist/SHA256SUMS.txt
dist/release-manifest.json
dist/ANSA-0.1.0-alpha.1-x64/                  staged portable directory
```

Nothing has been published. The release workflow produces the same names on a
tag.

## 12. Release process

`VERSION` → `CHANGELOG.md` section → `git tag v0.1.0-alpha.1` → push the tag →
`release.yml` runs the gates, packages, attests, publishes the release with
checksums and generated notes. Then: download the published installer, verify the
hash and metadata, and install it once on a machine that has no toolchain.

Detailed procedure, signing steps and rollback: [docs/RELEASING.md](docs/RELEASING.md).

## 13. GitHub configuration still required (owner, account-level)

1. Enable **Settings → Security → Private vulnerability reporting** (the advisory
   URL in `SECURITY.md` depends on it).
2. Enable **Discussions** if the community plan wants it.
3. Add repository **description**, **topics** (`gpui`, `launcher`, `productivity`,
   `raycast-alternative`, `rust`, `windows` are already set) and the **social
   preview** from `assets/branding/ansa-social-1280x640.png`.
4. Add a **branch protection rule / ruleset** on `main`: require the `CI` workflow,
   require review, block force-pushes.
5. Enable **Dependabot alerts** and security updates.
6. Enable **GitHub Pages** from `main` `/site` to serve `site/index.html` at
   `https://ansalabs.github.io/ansa/`.
7. Add secrets `WINDOWS_SIGNING_PFX_BASE64` and `WINDOWS_SIGNING_PASSWORD` **only**
   when a certificate exists.
8. Confirm the repository name `ansahq` → `ansalabs` redirect is intentional and
   that no old links need a note (historical records still use the old URL).

## 14. Discord setup

Not created. `community/DISCORD_SETUP.md` is an executable runbook: channels,
categories, role permissions, onboarding, AutoMod rules, GitHub notification
strategy, and a first-hour checklist. It states on its first line that the server
does not exist yet, and it does not invent an invite URL.

To go live: create the server, follow the runbook, put the real invite in
`README.md`, `SUPPORT.md`, `site/index.html` and the marketing kit. Nothing else
in this repository assumes the server exists.

## 15. Product Hunt kit

`marketing/product-hunt/`: `SUBMISSION.md` (name, taglines, description,
categories, gallery plan), `FOUNDER_COMMENT.md`, `OBJECTIONS.md` (technical
objections with factual replies), `LAUNCH_DAY_CHECKLIST.md`, `VIDEO_SCRIPT.md`.

## 16. Social and community kit

`marketing/`: `PRODUCT_POSITIONING.md`, `BRAND_GUIDELINES.md`, `LAUNCH_PLAN.md`,
`LAUNCH_CHECKLIST.md`, `CONTENT_CALENDAR.md` (30 days), `FAQ.md`,
`x/{PROFILE,LAUNCH_THREAD,POSTS}.md`, `hacker-news/SHOW_HN.md`,
`reddit/PLAN.md`, `linkedin/POSTS.md`, `peerlist/SUBMISSION.md`,
`youtube/SCRIPT.md`, `directories/PLATFORM_MATRIX.md`, `assets/README.md`.

All of it is draft: no account exists, no handle is claimed, and the copy avoids
every number this build cannot prove.

## 17. Remaining risks

| Risk | Severity | Note |
|---|---|---|
| No accessibility evidence | **high** | The largest real usability risk; needs NVDA/Narrator on hardware |
| Unsigned binaries | **high** | SmartScreen warning on every first run; trust blocker for strangers |
| No clean-machine install/upgrade test | **medium** | Installer works here; upgrade path unproven |
| No two-week dogfood | **medium** | Keyboard/focus regressions from real use are unknown |
| No crash reporting | **medium** | A crash is invisible to the project |
| No advisory gate on dependencies | **medium** | Dependabot is on; `cargo-audit` is not |
| Link preview residual risks (DNS rebinding, hostile origin) | **low–medium** | Bounded, documented, no per-site opt-out |
| DPAPI is user-bound | **low–medium** | Documented; same-user malware can unseal |
| Single-platform renderer dependency | **low** | GPUI 0.2.2 pinned; upgrade is a migration |

## 18. Decisions needed from the owner

1. **Signing**: buy a certificate (OV/EV or a cloud HSM such as Azure Trusted
   Signing), or ship unsigned indefinitely and keep saying so.
2. **Licence review**: accept the 744-package inventory as-is, or commission a
   legal read.
3. **Repository settings**: the list in §13 — approve or amend.
4. **Community**: create the Discord server now, or ship the alpha without one.
5. **Site hosting**: GitHub Pages from `/site`, or another host.
6. **Roadmap order**: confirm that accessibility and dogfooding stay ahead of any
   new feature work.
7. **Launch timing**: public beta needs the three failing gates closed; decide
   whether the alpha is announced privately first.

## 19. External accounts, credentials and services still needed

| Needed for | Item |
|---|---|
| Signing | Authenticode certificate + repository secrets |
| Discord | Server, invite URL, moderators |
| Landing page | GitHub Pages enabled (or another host + domain, if any) |
| Social launch | X/Bluesky/Mastodon accounts, Product Hunt account, Reddit account with subreddit-rule checks |
| Package managers | WinGet manifest PR after the first public release |
| Optional | Azure Trusted Signing / cloud HSM account for token-free CI signing |

No account was created, no credential was requested, and nothing was purchased.

## 20. Release-gate results

| Gate | Result |
|---|---|
| Clean production build | **PASS** |
| Windows installer generated | **PASS** |
| Clean Windows installation verified | **FAIL** — this machine only |
| Core workflows in the packaged app | **PASS (partial)** — installed binary startup verified |
| Critical security issues resolved | **FAIL** — no audit; no known open defect |
| No release-blocking crashes | **PASS (bounded)** |
| No exposed credentials | **PASS** |
| No broken primary workflows | **PASS (bounded)** |
| Upgrade/uninstall verified | **FAIL** — uninstall yes, upgrade no |
| Automated tests pass | **PASS** |
| Documentation reflects behaviour | **PASS** |
| Licence approved | **PARTIAL** — inventory, not legal review |
| Artifacts versioned | **PASS** |
| Download instructions clear | **PASS** |
| Privacy disclosures accurate | **PASS** |
| Known limitations documented | **PASS** |
| Support + vulnerability reporting | **PASS** |
| Launch assets accurate | **PASS (pending owner review)** |

## 21. Exact manual steps remaining before a public launch

1. **Review the diff and commit it.** Nothing in this work is committed; the tree
   also contains the pre-existing launcher-home work. Suggested split: docs+config,
   release tooling, UI/About, marketing/community.
2. **Tag and run the release** (`docs/RELEASING.md` steps 1–5) and confirm the
   workflow is green on the remote.
3. **Install on a Windows machine that never had a toolchain**: install, run the
   primary workflows, restart, change settings, uninstall, reinstall, confirm data
   survived. Record the result in `docs/VALIDATION.md` and flip the gate.
4. **Upgrade test**: install the previous build, then this one; confirm in-place
   upgrade and data preservation.
5. **Accessibility session**: NVDA or Narrator over search, results, action panel,
   settings and setup. File findings; fix or document.
6. **Two-week dogfood** with the log template; triage every regression.
7. **Apply the repository settings** in §13, including Pages and private reporting.
8. **Decide on signing** and, if approved, add the secrets and re-release.
9. **Create the Discord server** from the runbook and wire the invite into the
   four places listed in §14.
10. **Read the marketing drafts** and correct anything that does not sound like
    you; then schedule against `marketing/CONTENT_CALENDAR.md`.
11. **Re-run the gates** after the above and update `PRODUCTION_READINESS.md` —
    the verdict only changes when the evidence changes.
