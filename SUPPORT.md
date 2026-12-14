# Support

Ansa is a volunteer-run open-source project. There is no company behind it, no
paid tier, no support contract and no response-time guarantee. What exists:

| I need to… | Go here |
|---|---|
| Install, upgrade or uninstall Ansa | [docs/INSTALLATION.md](docs/INSTALLATION.md) |
| Learn a shortcut or a feature | [docs/USER_GUIDE.md](docs/USER_GUIDE.md) |
| Fix a problem I am hitting now | [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md) |
| Read common questions | [docs/FAQ.md](docs/FAQ.md) and [docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md) |
| Report a bug | [open a bug report](https://github.com/ansalabs/ansa/issues/new/choose) |
| Ask for a feature | [open a feature request](https://github.com/ansalabs/ansa/issues/new/choose) |
| Report a security issue | [SECURITY.md](SECURITY.md) — privately, never in a public issue |
| Contribute code or docs | [CONTRIBUTING.md](CONTRIBUTING.md) |
| See what is planned | [ROADMAP.md](ROADMAP.md) |
| Understand where my data lives | [PRIVACY.md](PRIVACY.md) |

A chat community is planned but **does not exist yet**. Until it does, GitHub
Issues is the single support channel, which is also where a resolution stays
searchable for the next person.

## Before opening an issue

1. Check [docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md). Many surprises
   (packaged-app switching, accessibility, no auto-update, unsigned binaries,
   missing quicklink authoring) are documented gaps rather than new bugs.
2. Search the existing issues, open and closed.
3. Reproduce once more and note the exact steps.

## What to include in a bug report

- Ansa version — `About Ansa`, or the installer filename
  (`ANSA-Setup-0.1.0-alpha.1-x64.exe`).
- Windows version and build (`winver`), display scaling, and whether the window
  is compact or expanded.
- What you did, what you expected, what happened.
- The relevant lines from `%LOCALAPPDATA%\Ansa\alpha\logs\desktop.log`, if the
  status line showed a failure.

## What never to include

- Clipboard contents, snippets, script bodies, API keys, tokens, passwords.
- Private file paths, your real name, your e-mail address or your machine name.
- Full memory dumps or a whole profile directory.

If a maintainer needs more, they will ask for a specific, redacted extract.

## Scope of support

In scope: installation problems, crashes, wrong or misleading behaviour, lost
settings, documentation errors, feature requests against the roadmap.

Out of scope: getting a third-party script to work, general Windows
troubleshooting, requests for paid features, and support for builds you modified
yourself. Regression reports for older prereleases are accepted but only the
newest prerelease receives fixes.
