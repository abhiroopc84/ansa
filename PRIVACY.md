# Privacy

Ansa is a local-first launcher. It has no account, no sign-in, no analytics, no
telemetry and no crash reporting. This document states exactly what stays on the
machine, what leaves it, and what it does not do. It describes version
`0.1.0-alpha.1`; if the behaviour changes, this file changes with it.

## What Ansa stores, and where

Windows, default location:

```
%LOCALAPPDATA%\Ansa\alpha\
```

| File or directory | Contents |
|---|---|
| `ansa.sqlite` (plus `-wal`, `-shm`) | settings, favourites and usage counters, quicklinks, snippets, scripts, generic records |
| `ansa.sqlite.lock`, `ansa.sqlite.lock.owner` | the single-instance lock and its owner record |
| `cache.sqlite` | rebuildable derived data (application catalog snapshots) |
| `vault/` (`vault.json`, `secrets/`) | vault metadata and sealed secret payloads |
| `clipboard-history/` (`history.json`, `manifest.json`) | clipboard index; payloads stay sealed |
| `icons/` | extracted 32×32 application icons, keyed by hash |
| `snapshots/` | database snapshots written by a backup request |
| `onboarding.json` | first-run progress and the shortcut-conflict result (written once setup runs) |
| `logs/` | runtime diagnostics once anything is logged: startup, provider failures, launch outcomes |

Set `ANSA_DATA_DIR` to use a different directory. `--data-dir` does the same for
the CLI.

The directory is per user. Nothing is written to `Program Files`, to
`HKEY_LOCAL_MACHINE`, or to another user's profile, and the application does not
require administrator rights.

**Logs contain no query text, no clipboard contents and no file contents.** They
record what happened (for example a denied activation), not what the user typed
or copied.

## What leaves the device

Only one path makes an outbound request: **link preview**.

When a copied item is an `http`/`https` link, or when a link row is selected in
clipboard history, Ansa fetches that URL once to show its title, description and
artwork. That request goes to the host named in the link — the same host your
browser would contact — and is bounded:

- `http`/`https` only; private, loopback and link-local hosts are refused, before
  the request and on every redirect;
- URLs containing credentials are refused;
- 4 s total and 2 s connect timeout, at most three redirects;
- at most 512 KiB of HTML and 1 MiB of image per preview;
- at most eight concurrent previews, at most 32 URLs kept in the session cache;
- nothing is written to disk, and the preview cache does not survive a restart.

Fetched strings are treated as untrusted display text. Preview images are
decoded, resized and re-encoded locally.

Everything else is offline: search, ranking, application discovery, launching,
the calculator, emoji search, window actions, snippets, scripts and quicklink
resolution. **No query text, clipboard body, snippet, script or usage statistic
is ever transmitted.**

## Clipboard history

Clipboard history is opt-in in the sense that it only records while Ansa runs,
can be paused, and has a private mode. Captured items are sealed with the
operating system's credential protection before they are written:

- **Windows:** DPAPI, scoped to the current user.
- **macOS:** a 32-byte key held in the login Keychain, with XChaCha20-Poly1305.
- **Linux:** Secret Service, with XChaCha20-Poly1305.

Consequences you should know:

- Sealing is **user-bound, not passphrase-bound**. Any process running as you can
  ask the OS to unseal the same data. It protects against another user account,
  a stolen disk image or a naive file copy — not against malware already running
  as you.
- `lock()` hides and re-gates the vault in the UI. It is not cryptographic
  re-authentication.
- Items that look like credentials are filtered heuristically. Heuristics are not
  proof; do not rely on them.
- Deleting `%LOCALAPPDATA%\Ansa\alpha` deletes the history permanently. There is
  no cross-machine or cross-user recovery.

## Snippets and scripts

Snippets are plain text stored in the local database — they are not encrypted, so
do not store secrets in them. Scripts are files on disk, executed with your
privileges and **not sandboxed**. Ansa shows the command before it runs it and
asks for confirmation for consequential actions, but it cannot contain what a
script you wrote does.

## Quicklinks

Quicklink records are unencrypted local JSON in the database. They hold URLs, not
credentials. They never invoke a shell: they resolve inert target data under an
HTTP(S)/local-path policy and open the result through the operating system.

## Usage and ranking data

Favourites, usage counts and recency are stored locally to rank results. A reset
control clears them. There is no ranking service, no "popular queries" feature
and no aggregation of any kind.

## What Ansa does not do

- no account, e-mail address or phone number
- no analytics SDK, no event tracking, no A/B testing
- no crash reporting or automatic log upload
- no ad, affiliate or referral network
- no cloud sync, no remote configuration
- no background update check (see [docs/RELEASING.md](docs/RELEASING.md))
- no access to your documents, e-mail, calendar or browser history

## Data you may want to delete

| Goal | Action |
|---|---|
| Remove everything | Delete `%LOCALAPPDATA%\Ansa\alpha`, then uninstall |
| Keep settings, drop clipboard history | Delete `blobs/` inside that directory |
| Reset ranking only | Settings → Usage → Clear learned data |
| Full reset without uninstalling | Close Ansa and delete `%LOCALAPPDATA%\Ansa\alpha` |

Uninstalling Ansa never deletes that directory on its own.

## Children and sensitive contexts

Ansa is a general-purpose launcher, not a children's product, and it makes no
claim about suitability for supervised or high-assurance environments.

## Changes to this policy

This file is versioned with the code. Material changes are listed in
[CHANGELOG.md](CHANGELOG.md) and in the release notes that ship with the build.

## Questions

Open an issue at <https://github.com/ansalabs/ansa/issues>. Do not include
clipboard contents, secrets or private paths in a public issue.
