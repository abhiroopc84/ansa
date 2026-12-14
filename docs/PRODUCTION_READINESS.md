# Production readiness

Tracking document for making Ansa a distributable product rather than a working
tree on one developer's machine. Every row states what was found, what changed,
how that was checked, and what is still missing. Nothing here is a score: a
release happens when the gates at the bottom pass, not when a percentage looks
good.

| | |
|---|---|
| Version under work | `0.1.0-alpha.1` |
| Base commit | `01e9b60` plus the uncommitted alpha work in this tree |
| Recorded | 2026-12-11 |
| Platform in scope | Windows 11 x64 |
| Full check record | [VALIDATION.md](VALIDATION.md) |
| Measurement record | [PERFORMANCE.md](PERFORMANCE.md) |
| Owner summary | [../LAUNCH_READINESS.md](../LAUNCH_READINESS.md) |

## Status legend

| Status | Meaning |
|---|---|
| **FIXED** | The defect is closed in this tree, with the check that proves it. |
| **IMPROVED** | A real gap was reduced but not closed; the residue is named. |
| **OPEN** | Not addressed. |
| **BLOCKED** | Cannot be closed here: needs a certificate, hardware, a second person or an external account. |
| **ACCEPTED** | Deliberately out of scope for this release, recorded so it is not a surprise. |

## Audit summary

| Area | Before | Now |
|---|---|---|
| Distributable artifact | none — a Cargo build | per-user installer + portable ZIP, checksums, SBOM, release manifest |
| Executable metadata | no icon, no version resource | icon + `VERSIONINFO` from `VERSION`, verified by packaging |
| Version source | `0.1.0` hard-coded in About, no tag discipline | `VERSION` + `version.py --check` in CI, tag must match |
| Release automation | none | tag-triggered Windows workflow with test gate, packaging, attestation, signing hook |
| Public documentation | developer notes written for the author | README product page + 12 user/engineering pages |
| Project files | README, LICENSE, SECURITY | + CONTRIBUTING, CODE_OF_CONDUCT, SUPPORT, PRIVACY, ROADMAP, CHANGELOG, THIRD_PARTY_NOTICES, templates, dependabot, CODEOWNERS |
| Brand assets | one 16px glyph | SVG master, PNG sizes, multi-size ICO, 1280×640 social card |
| Landing page | none | self-contained static page for GitHub Pages with real screenshots |
| Launch kit | none | 22 marketing files + 4 community files, no invented links or numbers |
| Dependency inventory | **stale — CI check failing** | regenerated (765 packages), check passes |
| Security disclosure | "no private contact exists" (false) | GitHub Security Advisories as the real channel |
| Accessibility | unverified | still unverified — now stated on every public surface |

## P0 — release blockers

| # | Finding | Status | Evidence |
|---|---|---|---|
| P0-1 | No way for a stranger to install Ansa; the only documented path was `cargo run`. | **FIXED** | `installer/ansa.iss` (Inno Setup 6, per-user, no elevation, Start Menu, uninstaller that preserves user data) + `scripts/release/package.ps1` + `ANSA-Setup-0.1.0-alpha.1-x64.exe` (6,555,877 bytes). Silent install, run, uninstall and data preservation executed — see [VALIDATION.md](VALIDATION.md#install-and-uninstall-drill). |
| P0-2 | The Windows binary had no icon and no version resource: a generic process in Task Manager, a blank version tab in Properties, no publisher. | **FIXED** | `apps/desktop/build.rs` embeds `ICON` + `VERSIONINFO` from `assets/branding/ansa.ico` and `VERSION`. Read back: `ProductName=Ansa`, `ProductVersion=0.1.0-alpha.1`, `CompanyName=Ansa contributors`; 32×32 icon extracts. Packaging fails when either is missing. |
| P0-3 | The dependency inventory was stale, so `inventory.py --check` (a blocking CI step) failed on the current lockfile. | **FIXED** | Regenerated: 765 packages, 65 not observed for the declared CI targets; `--check` exits 0. |
| P0-4 | Version had no single source; the About surface hard-coded `0.1.0` and no tag/version invariant existed. | **FIXED** | `VERSION` drives artifact names, the Windows resource and About (`crates/ui-gpui/src/lib.rs`, tests included). `scripts/release/version.py --check [--tag]` runs in `validate.ps1` and CI; the release workflow refuses a mismatched tag. |
| P0-5 | No release automation, checksums or SBOM for a download. | **FIXED** | `.github/workflows/release.yml`: fmt/clippy/tests/doctests/tooling gate → package → attest → `gh release create` with installer, ZIP, SPDX SBOM, `SHA256SUMS.txt`, `release-manifest.json`. |
| P0-6 | Public docs were written for the author; a newcomer could not install, understand or troubleshoot the product. | **FIXED** | README rewritten as a product page; `docs/GETTING_STARTED`, `INSTALLATION`, `USER_GUIDE`, `FAQ`, `TROUBLESHOOTING`, `KNOWN_LIMITATIONS`, `ARCHITECTURE`, `BUILDING`, `DEVELOPMENT`, `RELEASING`, `PERFORMANCE`, `VALIDATION`, plus `docs/README.md` index. |
| P0-7 | `SECURITY.md` said no private disclosure channel existed, although the public repository supports GitHub Security Advisories; and it described the product as if clipboard history were absent. | **FIXED** | Rewritten: advisory URL, response targets, supported versions, "not a vulnerability" list, supply-chain status, checksum verification. |
| P0-8 | No brand assets for an installer, taskbar or store presence; a deleted 16 px glyph was the only asset. | **FIXED** | `assets/branding/`: `ansa-icon.svg` master, 1024/512/256/128/64/32 PNGs, 7-size `ansa.ico`, `ansa-social.svg` + 1280×640 PNG. |
| P0-9 | The About surface carried false copy ("Foundation prototype", hard-coded `0.1.0`). | **FIXED** | `about_text()` reports the real version, links the repository/docs/issues/releases/privacy/license/notices and states the alpha boundaries; two tests pin the behaviour. |
| P0-10 | Clean-machine install, upgrade and uninstall were never executed, so "installable" was a claim about an installer definition. | **IMPROVED** | Executed here on an isolated directory: silent install, uninstall registration, Start Menu entry, installed binary smoke (exit 0), silent uninstall, data preserved. **Still missing:** a machine that never had a Rust toolchain, an in-place upgrade from an earlier build, and an install while a previous instance runs. |
| P0-11 | Binaries are unsigned; SmartScreen warns. | **BLOCKED** | No certificate. Signing is implemented behind `WINDOWS_SIGNING_PFX_BASE64` / `WINDOWS_SIGNING_PASSWORD` and verified in-script; [RELEASING.md](RELEASING.md#code-signing) documents acquisition. Release notes state "not code-signed" automatically. |
| P0-12 | Accessibility (screen reader, keyboard-only traversal on real assistive tech) is unverified. | **BLOCKED** | Needs an NVDA/Narrator session on hardware. `docs/framework-gate.md` and `docs/adr/0002-accessibility-investigation.md` hold the analysis; every public surface now states the gap. |
| P0-13 | No continuous daily-use evidence. | **BLOCKED** | Requires two weeks of real use with triage; the log template is `docs/alpha/dogfood-log-template.md`. |

## P1 — required production improvements

| # | Finding | Status | Evidence / residue |
|---|---|---|---|
| P1-1 | No vulnerability-advisory gate on dependencies (no `cargo-audit`/`cargo-deny`). | **IMPROVED** | `.github/dependabot.yml` adds weekly Cargo + monthly Actions updates, with GPUI deliberately pinned. Advisories are still reviewed by hand; `cargo-audit` is not wired in. |
| P1-2 | Quicklink authoring/preview/import is CLI-only, with Ansa closed. | **OPEN** | Documented in [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md) and [ROADMAP.md](../ROADMAP.md) item 6. |
| P1-3 | Favourites persist, but usage/recency ranking signals do not survive a restart in the desktop alpha. | **OPEN** | Roadmap item 5. |
| P1-4 | Extracted application icons are cached (`icons/`) but not rendered in result rows. | **OPEN** | Roadmap item 8. |
| P1-5 | The global hotkey cannot be rebound from the UI; a conflict is reported only. | **OPEN** | Roadmap item 4 area; `docs/alpha/known-limitations.md`. |
| P1-6 | Mixed-DPI multi-monitor transitions are a known weak spot. | **OPEN** | Documented in [TROUBLESHOOTING.md](TROUBLESHOOTING.md#the-window-is-the-wrong-size-or-ignores-my-mode). |
| P1-7 | About links are plain text, not activatable rows. | **OPEN** | `about_text()` says so; the settings-page pattern is the natural follow-up. |
| P1-8 | No desktop backup/restore screen; verified backup exists only in storage/CLI. | **OPEN** | `ansa storage --demo` proves the storage path; the UI is missing. |
| P1-9 | No crash-recovery drill, and logs are only created once something is logged. | **OPEN** | Stated in [PRIVACY.md](../PRIVACY.md) and [KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md). |
| P1-10 | The renderer needs a working Direct3D driver; RDP/VM sessions may fail. | **ACCEPTED** | An open framework/driver gate, not a fixable product defect in this cycle; [BUILDING.md](BUILDING.md) and troubleshooting point at it. |
| P1-11 | `ansa doctor` reports `clipboard capture: unsupported` and `window control: unsupported` even though the desktop implements both. The `Platform` capability struct in `crates/platform-api` is stale relative to the Windows adapter, and a test pins the old answer. | **OPEN** |
| P1-12 | The first-run setup surface is real but not automatic, and it leaked internal wording (`Welcome · not-started`, `Keyboard focus: 1 of 3`) with a header that clipped at 820 px. | **IMPROVED** | Copy and header fixed; captured from the running build (`docs/alpha/screenshots/setup/`). Auto-opening it on a fresh profile is still a product decision, because `Close` currently does not record a dismissal. | Found by running `doctor` against this build (`182 total · 135 classic · 47 packaged · 5 broken`). Misleading diagnostic output; the product behaviour is correct. Fix = wire the Windows capability flags through `platform-api` and update the test. |

## P2 — desirable improvements

| # | Finding | Status |
|---|---|---|
| P2-1 | No WinGet/Scoop/Chocolatey manifest, so package-manager users cannot install it normally. | **OPEN** — a WinGet manifest needs a published release first; the artifact naming is already stable. |
| P2-2 | No update check. | **ACCEPTED** for alpha; blocked on signing for a safe implementation. |
| P2-3 | Theme and glass are process-scoped, not persisted. | **OPEN** — small change in `PreferenceControl`. |
| P2-4 | No localization; UI strings are not externalised. | **OPEN** — [CONTRIBUTING.md](../CONTRIBUTING.md) explicitly asks people not to start translations yet. |
| P2-5 | Installer licence page shows the full Apache-2.0 text rather than a summary. | **ACCEPTED** — accurate, if long. |
| P2-6 | Marketing/Discord content has no owner-assigned reviewer. | **OPEN** — the kits are drafts until the owner reads them. |
| P2-7 | Historical docs still link `github.com/ansahq/ansa` (the pre-rename URL, which GitHub redirects). | **ACCEPTED** — rewriting historical CI links would falsify records; new material uses `ansalabs`. |

## P3 — future enhancements

- Extension/plugin runtime with a sandbox and permission model (no runtime ships today).
- Agent/MCP execution surfaces (views are scaffolds; `crates/tools` has a frozen contract).
- File search, MSIX-based update channel, macOS/Linux native acceptance, ARM64 native build.
- Per-site network opt-out for link previews; persistent preview cache.
- Telemetry **only** if a future product decision makes it opt-in and documented — not planned now.

## Windows distribution decision

Evaluated for a Rust binary with no runtime dependencies:

| Option | Verdict |
|---|---|
| **Inno Setup installer (chosen)** | Single `.exe`, per-user install with no elevation, Start Menu and uninstall entries, optional autostart, LZMA2 compression (6.25 MB), works on Windows 11 x64, no MSI authoring toolchain or WiX dependency in CI, easy to sign. Runs unattended with standard switches. |
| MSI (WiX) | Better for enterprise deployment and Group Policy, at the cost of a WiX toolchain, an MSI-specific authoring model and a harder per-user/no-elevation story. No enterprise requirement exists yet. |
| MSIX | Best update and container story, but requires signing (we have no certificate), a Store identity or a sideload policy, and it changes filesystem/virtualisation behaviour for an app that writes to `%LOCALAPPDATA%`. Rejected as the primary format for an unsigned alpha. |
| Portable ZIP (shipped alongside) | Zero install, works from a USB stick; no Start Menu, no uninstall entry, no update path. Shipped because the audience expects it and it costs one extra artifact. |
| WinGet | A distribution channel, not a packaging format; needs a published release and manifest PR. Deferred (P2-1). |
| Microsoft Store | Requires a developer account, certification and signing; out of scope. |

Trade-off recorded: the installer is per-user only. A machine-wide install would
need elevation, which the project refuses to require.

## Repository hygiene audit

| Check | Result |
|---|---|
| Committed secrets (tokens, keys, certificates) | None found. The only matches for token-shaped strings are redaction fixtures in `crates/clipboard` tests and the filter's own pattern list. |
| Hard-coded developer paths (`C:\Users\abhir`) | None in tracked files. |
| `TODO` / `FIXME` / `unimplemented!` in product code | None. |
| Dead relative links in Markdown | Zero at the time of the sweep (README + `docs/**`). |
| Committed build output | `dist/` is now git-ignored; `target/` was already ignored. `outputs/` holds design research, not binaries. |
| Licence of bundled assets | Recorded in [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md): Geist and Micro 5 (OFL 1.1), Lucide (ISC), Rust/UI (MIT), Unicode data (Unicode-3.0). |
| Dependency inventory | Generated and CI-checked; 744 third-party packages, `NOASSERTION` kept verbatim where the manifest is non-SPDX. |
| Signed-in credentials in CI | Workflows use `persist-credentials: false` on checkout and the default `GITHUB_TOKEN`, except the release job which requests `contents: write` for publishing. |

## Security posture

Threat model in one paragraph: Ansa runs as the user, reads the Start Menu,
launches what the user selects, stores user text and sealed clipboard payloads,
and runs user-authored scripts with the user's privileges. The interesting
attack surfaces are therefore (1) discovered metadata (`.lnk` targets, AUMIDs)
reaching a process launch, (2) remote content in link previews, (3) the sealed
store, and (4) scripts.

Controls in place: no shell construction from metadata; bounded Shell Link
parser; AUMID allowlist; HTTP(S)-only inert quicklink targets; public-host-only
preview fetches with size/time caps and re-encoded images; DPAPI/Keychain/Secret
Service sealing with no plaintext fallback; explicit confirmation for
consequential actions; uncertain outcomes reported, never retried; logs carry no
content; no elevation.

Residual risks, stated rather than hidden: DPAPI is user-bound (same-user
processes can unseal); heuristics for sensitive clipboard items are not proof;
scripts are not sandboxed; DNS rebinding and a hostile preview origin remain;
`lock()` is a UI gate, not re-authentication; the supply chain has no automated
advisory gate yet.

## Testing strategy

What exists and runs: 976 unit/integration tests across 40 binaries, doctests,
clippy with `-D warnings`, a native startup smoke, a 102-stage synthetic
interaction journey (keyboard routing, modes, action panel, appearance, native
compact/expanded geometry), Python tooling tests for the inventory, reference
ledger, acceptance gate and release versioning, and two asserted latency
benchmarks.

What is missing: a real screen-reader pass, physical-keyboard/IME runs, an
installer upgrade test on a clean machine, a packaged-app launch matrix, a
crash/restart drill, an ENOSPC/power-loss induction around SQLite commits, and a
long-session leak check. Each is listed with its owner-facing consequence in
[KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

## Open-source readiness

| File | State |
|---|---|
| `README.md` | rewritten as the product page |
| `LICENSE` | Apache-2.0, unchanged |
| `CONTRIBUTING.md` | new: setup, change loop, conventions, testing, review |
| `CODE_OF_CONDUCT.md` | new: Contributor Covenant 2.1, private reporting route |
| `SECURITY.md` | rewritten around GitHub Security Advisories |
| `SUPPORT.md` | new: channels, what to include, what never to paste |
| `PRIVACY.md` | new: exact data flows, storage layout, deletion recipes |
| `CHANGELOG.md` | new: Keep a Changelog, real history |
| `ROADMAP.md` | new: gate-ordered, no invented dates |
| `THIRD_PARTY_NOTICES.md` | new: fonts, icons, dataset, adapted code, inventory |
| `.editorconfig`, `.gitignore` | added / extended (`dist/`, signing material) |
| `.github/ISSUE_TEMPLATE/*` | bug form, feature form, config with security + support routing |
| `.github/PULL_REQUEST_TEMPLATE.md` | new |
| `.github/dependabot.yml` | Cargo weekly (GPUI pinned), Actions monthly |
| `.github/CODEOWNERS` | new, security-sensitive paths listed |
| `.github/workflows/release.yml` | new, tag-triggered |
| `docs/*` | 13 new pages (see [docs/README.md](README.md)) |
| `marketing/*`, `community/*` | 22 + 4 files; content is draft until the owner reviews it |

Repository settings that still need to be applied by the owner: enable GitHub
Discussions, enable private vulnerability reporting, add topics and a social
preview, turn on branch protection or a ruleset requiring the `CI` workflow, and
enable Dependabot alerts. These are account-level switches, not code.

## Release gates

| Gate | Status | Evidence |
|---|---|---|
| Clean production build succeeds | **PASS** | `cargo build --release --locked -p ansa-desktop`, exit 0 |
| Windows installer is generated | **PASS** | `ANSA-Setup-0.1.0-alpha.1-x64.exe`, 6,555,877 bytes, metadata verified |
| Clean Windows installation verified | **FAIL** | Executed on this machine only; no toolchain-free machine yet |
| Core workflows work in the packaged application | **PASS (partial)** | Installed binary startup smoke exit 0; the 102-stage journey runs against the same code path, not the installed binary |
| Critical security issues resolved | **FAIL** | No audit; residual risks documented, no known exploitable defect open |
| No known release-blocking crashes | **PASS (bounded)** | No crash observed in any run here; no crash-reporting channel exists to know about others |
| No exposed credentials | **PASS** | Secret sweep clean; no signing material committed |
| No broken primary workflows | **PASS (bounded)** | Tests + synthetic journey green; real-hardware journeys unverified |
| Upgrade and uninstallation verified | **FAIL** | Uninstall verified here; upgrade path not executed |
| Automated tests pass | **PASS** | 976 passed / 0 failed / 9 ignored; clippy and fmt clean |
| Documentation reflects actual behaviour | **PASS** | Written against this build; storage paths, commands and calculator outputs re-verified during writing |
| Licensing approved and appropriate | **PARTIAL** | Assets documented; the 744-package licence review is a lockfile inventory, not a legal review |
| Release artifacts versioned | **PASS** | `VERSION` + numeric resource + installer metadata + tag check |
| Download instructions clear | **PASS** | README, INSTALLATION, landing page |
| Privacy disclosures accurate | **PASS** | Rewritten from the code paths, including the DPAPI caveat |
| Known limitations documented | **PASS** | `docs/KNOWN_LIMITATIONS.md` + engineering record |
| Support and vulnerability reporting exist | **PASS** | `SUPPORT.md` + GitHub Security Advisories |
| Launch assets accurately represent the application | **PASS (pending review)** | Real screenshots only; marketing copy drafted from verified facts, awaiting owner read |

## Remaining blockers by owner

1. **Code-signing certificate** (or a decision to ship unsigned indefinitely).
2. **A clean Windows machine** for install/upgrade/uninstall acceptance.
3. **An accessibility session** (NVDA or Narrator) — the single largest product
   risk that code cannot close alone.
4. **Two weeks of dogfooding** with triage.
5. **Account-level repository settings** and, if wanted, the Discord server,
   GitHub Pages, and any social accounts.
6. **A licence review decision** for the third-party inventory.

## What this work deliberately did not do

- No feature was invented to fill a gap in the marketing story.
- No performance number was copied from a document without re-measuring it here.
- No "production ready" claim: the gates above still contain three FAILs.
- No git history rewrite, no tag, no release publication, no external account
  created, no money spent.
