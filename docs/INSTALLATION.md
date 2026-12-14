# Installation

Ansa ships as a per-user Windows application. Nothing needs administrator rights,
a Rust toolchain, Python or Node.js — those are only needed if you build it
yourself ([docs/BUILDING.md](BUILDING.md)).

- [Download](#download)
- [Verify the download](#verify-the-download)
- [Install](#install)
- [First run](#first-run)
- [Portable use](#portable-use)
- [Upgrading](#upgrading)
- [Silent install](#silent-install)
- [Uninstalling](#uninstalling)
- [Where everything lives](#where-everything-lives)
- [Requirements and compatibility](#requirements-and-compatibility)

## Download

<https://github.com/ansalabs/ansa/releases> → the newest `v0.1.0-alpha.1`
prerelease (mark the "Include prereleases" option if GitHub hides it).

| Artifact | Use it when |
|---|---|
| `ANSA-Setup-0.1.0-alpha.1-x64.exe` | You want a normal install with a Start Menu entry and an uninstaller. **Recommended.** |
| `ANSA-0.1.0-alpha.1-x64-portable.zip` | You want to run it from a folder, a USB stick or a machine you do not want to install into. |
| `SHA256SUMS.txt` | Always. Use it to check the file you downloaded. |
| `ANSA-0.1.0-alpha.1-sbom.spdx.json` | You want the dependency inventory for review. |

## Verify the download

```powershell
Get-FileHash .\ANSA-Setup-0.1.0-alpha.1-x64.exe -Algorithm SHA256
```

Compare the output with the matching line in `SHA256SUMS.txt` from the same
release page. Both the file and the checksum come from the release, so this
detects a corrupted or swapped download, not a compromised release — for that,
compare against the checksum published in the release notes.

**The binaries are not code-signed.** Windows SmartScreen will probably show
"Windows protected your PC" on first run:

1. **More info**
2. **Run anyway**

This is expected. Ansa cannot remove the warning without a code-signing
certificate; the project does not claim otherwise, and no reputation will
accumulate until signed builds exist.

## Install

1. Run `ANSA-Setup-<version>-x64.exe`.
2. Select **Customize** to change the location, add a desktop shortcut, or start
   Ansa at sign-in. Both optional shortcuts are off by default.
3. Choose **Install for Windows** to install for your account. The default
   location is `%LOCALAPPDATA%\Programs\Ansa`.

The wizard is keyboard-first: arrow keys move between actions, `Enter` runs the
focused one, and `Esc` returns to the landing page. The options page shows the
per-user install that the app supports today — there is no machine-wide or
administrator install to choose.

## First run

Open Ansa from the installer to choose a launcher shortcut. `Ctrl+Space` is the
default. Choose **Record your own…** to enter a different combination, then
press `Enter` to confirm. If that combination is taken, choose another.

You can also open Ansa from the Start Menu and run `Start Setup` at any time.
Your shortcut toggles the launcher while Ansa is running. `Escape` hides the
launcher from an empty search; `Ctrl+Q` quits.

Next steps: [docs/GETTING_STARTED.md](GETTING_STARTED.md) for a five-minute tour,
[docs/USER_GUIDE.md](USER_GUIDE.md) for everything else.

## Portable use

```powershell
Expand-Archive .\ANSA-0.1.0-alpha.1-x64-portable.zip -DestinationPath .\Ansa
.\Ansa\ANSA-0.1.0-alpha.1-x64\ansa-desktop.exe
```

The portable build has the same behaviour as the installed one, including the
data directory below. To keep settings beside the executable instead, set the
data directory explicitly before launching:

```powershell
$env:ANSA_DATA_DIR = "$PWD\Ansa\data"
.\ansa-desktop.exe
```

There is no portable "installer-free registry footprint" claim to make: the app
writes only to the data directory and, while running, registers the global
hotkey with the OS.

## Upgrading

Run the newer installer over the old one. The installer keeps a stable
application identity, so it upgrades in place instead of installing side by side,
and it never touches your data directory.

Honest status: the upgrade path is exercised by the installer definition and is
not yet verified on a clean machine by a second tester — that is an open release
gate in [docs/PRODUCTION_READINESS.md](PRODUCTION_READINESS.md).

Because there is no auto-update, you will not be told a new version exists. Watch
the repository's releases (GitHub → **Watch → Custom → Releases**) if you want
that notification.

## Silent install

Inno Setup's standard switches work:

```powershell
.\ANSA-Setup-0.1.0-alpha.1-x64.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- `
  /TASKS="" /DIR="$env:LOCALAPPDATA\Programs\Ansa"
```

`/TASKS=""` skips both the desktop shortcut and autostart. `/LOG="C:\path\install.log"`
writes an installer log if something goes wrong.

Uninstall silently:

```powershell
& "$env:LOCALAPPDATA\Programs\Ansa\unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
```

## Uninstalling

Settings → Apps → Installed apps → **Ansa** → Uninstall, or run
`%LOCALAPPDATA%\Programs\Ansa\unins000.exe`.

The uninstaller removes the program files, the Start Menu entry and the uninstall
registration. **It deliberately does not delete your data** in
`%LOCALAPPDATA%\Ansa\alpha`, so reinstalling keeps your favourites, snippets,
scripts and settings. To remove everything:

```powershell
& "$env:LOCALAPPDATA\Programs\Ansa\unins000.exe" /VERYSILENT
Remove-Item -Recurse -Force "$env:LOCALAPPDATA\Ansa"
```

There is no separate "repair" option: reinstalling over the existing copy is the
repair path.

## Where everything lives

| Path | Contents | Removed by uninstall |
|---|---|---|
| `%LOCALAPPDATA%\Programs\Ansa\` | `ansa-desktop.exe`, uninstaller, license, notices | yes |
| `%LOCALAPPDATA%\Ansa\alpha\ansa.sqlite` | settings, favourites, quicklinks, snippets, scripts | **no** |
| `%LOCALAPPDATA%\Ansa\alpha\cache.sqlite` | rebuildable catalog cache | **no** |
| `%LOCALAPPDATA%\Ansa\alpha\vault\` | sealed secrets | **no** |
| `%LOCALAPPDATA%\Ansa\alpha\clipboard-history\` | clipboard index and sealed payloads | **no** |
| `%LOCALAPPDATA%\Ansa\alpha\icons\` | extracted application icons | **no** |
| `%LOCALAPPDATA%\Ansa\alpha\logs\` | runtime diagnostics (no content) | **no** |
| `%LOCALAPPDATA%\Ansa\alpha\onboarding.json` | first-run progress | **no** |
| `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Ansa\` | Start Menu shortcut | yes |
| `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\` | Add/remove entry | yes |

No machine-wide (`HKLM`) keys are written, and no service is installed. Details:
[PRIVACY.md](../PRIVACY.md).

## Requirements and compatibility

| | |
|---|---|
| Windows 11 x64 (build 22000+) | **Tested target.** |
| Windows 10 x64 | Not tested. The installer's minimum is Windows 10, but no acceptance run exists. |
| Windows 11 ARM64 | Runs the x64 build under emulation. Not tested; no native ARM64 binary exists. |
| GPU | Direct3D-capable adapter and driver. Glass needs Windows 11 transparency effects; without it Ansa reports "Glass: Unavailable" and stays opaque. |
| RAM | ~150 MB peak in the development measurements ([docs/PERFORMANCE.md](PERFORMANCE.md)) |
| Disk | ~60 MB installed, plus user data |
| Antivirus | Unsigned binaries are sometimes flagged heuristically. Do not disable your AV; verify the checksum and, if you want, build from source. |
| Multiple sessions | One instance per user session; a second launch is refused by the single-instance lock rather than corrupting storage. |

## If something goes wrong

[docs/TROUBLESHOOTING.md](TROUBLESHOOTING.md) covers a blocked install, a hotkey
that does nothing, a launcher that will not appear, a corrupted database and how
to reset without losing what matters.
