# Releasing

How a commit becomes a downloadable Windows build. Everything is reproducible
from a tagged commit; nothing is uploaded by hand.

- [Version scheme](#version-scheme)
- [Release procedure](#release-procedure)
- [What the workflow produces](#what-the-workflow-produces)
- [Verifying your own build](#verifying-your-own-build)
- [Code signing](#code-signing)
- [Rollback](#rollback)
- [Channels](#channels)
- [What is still missing](#what-is-still-missing)

## Version scheme

| File | Holds | Why |
|---|---|---|
| `VERSION` | `0.1.0-alpha.1` | The released product version. Drives artifact names, the Windows `VERSIONINFO` resource and the About surface. |
| `Cargo.toml` → `[workspace.package] version` | `0.1.0` | Cargo cannot put a prerelease here: intra-workspace path dependencies use caret requirements and Cargo rejects a prerelease for them. |

`python scripts/release/version.py --check` proves the two agree, and
`--tag vX` additionally proves the git tag matches. CI and the release workflow
both run it, so a mismatched release cannot be published.

Semantic versioning, with the project's own reading of maturity:

| Version | Meaning |
|---|---|
| `0.x.y-alpha.N` | Public alpha. Gaps are documented; not for production use. |
| `0.x.y-rc.N` | Release candidate: gates in [PRODUCTION_READINESS.md](PRODUCTION_READINESS.md) are met except the ones listed in the release notes. |
| `1.0.0` | Only when every P0 gate in that document passes. |

## Release procedure

1. **Bump the version.** Edit `VERSION` (and the Cargo core if the major/minor/
   patch changed), then:

   ```powershell
   python scripts/release/version.py --check
   python scripts/dependencies/inventory.py      # if Cargo.toml changed
   ```

2. **Write the changelog.** Move everything under `[Unreleased]` in
   [CHANGELOG.md](../CHANGELOG.md) into a new `## [x.y.z-suffix] — YYYY-MM-DD`
   section. The release notes are extracted from that section by
   `scripts/release/notes.py`, so a missing or empty section fails the workflow.

3. **Run the gate locally.**

   ```powershell
   pwsh -File scripts/validate.ps1 -Offline
   pwsh -File scripts/release/package.ps1 -RequireInstaller -SmokeTest -Offline
   ```

4. **Commit and tag.**

   ```sh
   git commit -am "release: v0.1.0-alpha.1"
   git tag -a v0.1.0-alpha.1 -m "Ansa 0.1.0-alpha.1"
   git push origin HEAD --tags
   ```

   The tag is the release trigger. Pushing the tag runs
   [`.github/workflows/release.yml`](../.github/workflows/release.yml).

5. **Watch the workflow.** It re-runs fmt, clippy, the full test suite, doctests,
   the tooling tests and the acceptance-gate check before it builds anything. A
   red run publishes nothing.

6. **Verify the published release.** Download the installer from the release
   page and check:

   ```powershell
   Get-FileHash .\ANSA-Setup-0.1.0-alpha.1-x64.exe -Algorithm SHA256
   Get-Content .\SHA256SUMS.txt
   (Get-Item .\ANSA-Setup-0.1.0-alpha.1-x64.exe).VersionInfo | Format-List
   ```

   The hash must match, and `ProductVersion` must equal `VERSION`.

7. **Install it once, on a machine without the toolchain,** and run the primary
   workflows. A release that was never installed is not released.

## What the workflow produces

| Artifact | Contents |
|---|---|
| `ANSA-Setup-<version>-x64.exe` | Inno Setup per-user installer, `PrivilegesRequired=lowest`, Start Menu entry, optional desktop shortcut/autostart, uninstaller that preserves user data |
| `ANSA-<version>-x64-portable.zip` | Staged directory: `ansa-desktop.exe`, `README-FIRST.txt`, `LICENSE`, `PRIVACY.md`, `THIRD_PARTY_NOTICES.md`, `CHANGELOG.md` |
| `ANSA-<version>-sbom.spdx.json` | SPDX 2.3 inventory from `Cargo.lock` (765 packages at this version) |
| `SHA256SUMS.txt` | Lower-case hex SHA-256, two spaces, one line per artifact |
| `release-manifest.json` | Version, channel, commit, dirty flag, signing state, toolchain, per-artifact size and hash |
| GitHub attestation | Build provenance for the ZIP and the installer (`actions/attest-build-provenance`) |

Artifact names never change shape between releases: `ANSA-Setup-<version>-x64.exe`
is what the README, the landing page and the marketing kit point at.

## Verifying your own build

```powershell
# metadata
(Get-Item target\release\ansa-desktop.exe).VersionInfo |
  Select-Object ProductName, ProductVersion, CompanyName, FileDescription

# icon is embedded (32x32 extraction, not a guess)
Add-Type -AssemblyName System.Drawing
[System.Drawing.Icon]::ExtractAssociatedIcon("$PWD\target\release\ansa-desktop.exe").Width

# packaged, not just built
pwsh -File scripts/release/package.ps1 -SkipBuild -SmokeTest
```

`package.ps1` fails when `ProductName` is not `Ansa` or `ProductVersion` does not
match `VERSION`. That is deliberate: `build.rs` degrades gracefully without the
Windows SDK, and a degraded binary must not reach a release.

## Code signing

No certificate exists yet, so every published build is unsigned and SmartScreen
may warn. Do not claim otherwise anywhere — the release notes say it explicitly.

To enable signing, without changing any code:

1. Obtain an Authenticode code-signing certificate (an OV certificate works; an
   EV certificate earns SmartScreen reputation faster). A hardware token or a
   cloud HSM (Azure Trusted Signing, DigiCert KeyLocker) is the modern option;
   both require an account and a payment decision by the owner.
2. Export the certificate as a `.pfx` and base64-encode it:
   `[Convert]::ToBase64String([IO.File]::ReadAllBytes('cert.pfx'))`.
3. Add repository secrets — never commit them:
   - `WINDOWS_SIGNING_PFX_BASE64`
   - `WINDOWS_SIGNING_PASSWORD`
4. Re-run the release. `package.ps1` signs the staged executable and the
   installer **before** writing checksums, then verifies
   `Get-AuthenticodeSignature` returns `Valid`; the release notes switch to the
   signed wording automatically.

Signing with a hardware token in CI needs a runner with the token attached and a
different `signtool` invocation (`/sha1 <thumbprint> /sm`); the script's signing
block is the only place that changes.

## Rollback

There is no auto-update, so a bad release is corrected by publishing a new one:

1. Unpublish the bad release (`gh release edit <tag> --draft`) so it stops being
   the "latest" download.
2. Publish `x.y.z+1` with the fix and an honest note in the changelog.
3. If the problem is data-destructive, say exactly which file is affected and
   what to restore; the data directory is
   `%LOCALAPPDATA%\Ansa\alpha` and users are told to back it up in
   [PRIVACY.md](../PRIVACY.md).

Never delete a published tag that users may have downloaded; move the download
target instead.

## Channels

| Channel | How |
|---|---|
| Prerelease | A version with a suffix (`-alpha.N`, `-rc.N`) is published with GitHub's prerelease flag; it never becomes "latest". |
| Stable | A plain `X.Y.Z` tag. |

There is no separate beta feed and no staged rollout: GitHub Releases plus the
prerelease flag is the mechanism.

## What is still missing

- **No auto-update.** Users must download manually; the app does not check for
  versions. An update path needs signature verification first.
- **No signing certificate** (see above).
- **No `cargo-audit`/`cargo-deny` advisory gate** in CI; dependency advisories
  are reviewed by hand.
- **No clean-machine install evidence** from a second tester yet.
- **No macOS or Linux release pipeline.** Those adapters are compile-checked, not
  supported.

These are tracked with evidence in
[PRODUCTION_READINESS.md](PRODUCTION_READINESS.md) and summarised in
[../LAUNCH_READINESS.md](../LAUNCH_READINESS.md).
