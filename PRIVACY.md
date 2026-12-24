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
| `extensions/` | user-supplied extension manifests (read only) and `state.json`, which stores the enabled/disabled map and saved Color Picker favorites (hex value and color name only) |
| `ai/` (`config.sealed.json`, `chats/*.sealed.json`, `exports/*.md`) | vault-sealed AI configuration and chat history; created lazily while AI is enabled. Excluded from database backups |

Set `ANSA_DATA_DIR` to use a different directory. `--data-dir` does the same for
the CLI.

The directory is per user. Nothing is written to `Program Files`, to
`HKEY_LOCAL_MACHINE`, or to another user's profile, and the application does not
require administrator rights.

**Logs contain no query text, no clipboard contents and no file contents.** They
record what happened (for example a denied activation), not what the user typed
or copied.

## What leaves the device

Several paths inside Ansa can make outbound requests: **link previews**,
the **extension catalog** and official **GitHub** and **Spotify** extensions
(including optional Spotify login), and — only when you explicitly enable and
configure them — **AI providers, web search, MCP servers and CLI providers**.
Everything else is local.

### Link previews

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

### Extension catalog, GitHub and Spotify extension APIs

These requests happen only from inside the Extensions surface or the
corresponding installed official extension:

- **Extension catalog** (`raw.githubusercontent.com/useansa/extensions`): when
  you open **Extensions → Browse Extensions** or choose an extension to install,
  Ansa fetches `index.json` and the selected `<folder>/extension.json` package
  from the public `useansa/extensions` repository. No user data, query or token
  is sent. The catalog index is bounded to 256 KiB, the package manifest to
  32 KiB, and the SHA-256-pinned WebAssembly binary to 4 MiB. The plugin runs
  locally in a `wasmi` sandbox with no imports, bounded memory/instructions and
  bounded JSON I/O; its returned actions are checked against declared
  permissions and `allowed_hosts`. Installed manifests and binaries are stored
  under `extensions/catalog/`. `ANSA_EXTENSIONS_CATALOG_URL` can point at an
  HTTPS mirror or a loopback test server.
- **GitHub** (`api.github.com`): extension searches you type in `github ` are
  sent after a short debounce; the hub's My Pull Requests, My Issues,
  Notifications and My Repositories rows fetch your data when chosen. The
  request contains the search text and standard HTTP headers. A token is read
  from `ANSA_GITHUB_TOKEN`, otherwise from `gh auth token` if GitHub CLI is
  signed in, and sent in the Authorization header. A successful CLI token is
  cached in memory for up to 5 minutes. Without a token, public searches still
  go to GitHub unauthenticated and are rate-limited by GitHub.
- **Spotify** (`accounts.spotify.com` and `api.spotify.com`): runs only
  from the installed official Spotify surface.
  - **Optional login:** the first time you open Spotify, ansa asks whether to
    log in; you can answer **Not now** and the choice is remembered. When you
    choose **Log in with Spotify**, ansa binds an ephemeral loopback listener on
    `127.0.0.1` (the Spotify redirect path defaults to `/callback`; register
    `http://127.0.0.1:8888/callback` or another loopback path in your Spotify
    app), opens Spotify's authorization page in your browser with the public
    `ANSA_SPOTIFY_CLIENT_ID`, PKCE challenge, state and scopes
    `user-read-private user-read-email`, then exchanges the returned
    authorization code for access and refresh tokens.
    It sends the access token to `api.spotify.com/v1/me` once to read your
    display name. The tokens and display name are sealed by `ansa-vault` under
    `vault/secrets/ansa-spotify-oauth.sealed` (DPAPI on Windows, Keychain on
    macOS, Secret Service on Linux); no plaintext token file is written.
    Access tokens refresh automatically against `accounts.spotify.com`;
    **Log out of Spotify** deletes the sealed secret. The callback listener
    accepts only the configured path with the exact one-time state, caps
    requests at 8 KiB and stops after success, failure or 3 minutes.
  - **Catalog search:** with a stored login, your user access token and search
    text are sent to `api.spotify.com/v1/search`. Without a login, setting both
    `ANSA_SPOTIFY_CLIENT_ID` and `ANSA_SPOTIFY_CLIENT_SECRET` uses a Client
    Credentials token (cached in memory for at most 50 minutes) instead. Without
    either, nothing is sent and searches hand off to the Spotify app or web
    player.
  - Response bodies are bounded (4 MiB search, 64 KiB token/profile), timeouts
    are short, and responses are treated as untrusted display text. Tokens,
    query text and responses are not logged.
- Third-party manifests cannot make requests or start login.

Everything else inside Ansa is offline: root search, ranking, application
discovery, launching, the calculator, emoji search, window actions, snippets,
scripts, quicklink resolution and all third-party manifest commands. **No root
query, clipboard body, snippet, script or usage statistic is ever transmitted
by Ansa.**

Some actions hand off to other software, which then applies its own network
policy: extensions open URLs or app URIs in your browser or registered app, and
the official Homebrew extension runs your installed `brew` executable when you
press Enter on a shown command. `brew` can download package definitions and
packages from the network. Third-party extension manifests are inert JSON and
cannot make requests from inside Ansa.

## AI, web search, MCP and CLI providers (all off by default)

AI is off until you turn it on in **Settings → AI**. While it is off, no AI
commands are registered, no chat history files are created and no AI network
calls are made. When you enable it, the following paths can leave the device,
each only because you configured and used it:

- **API providers** (OpenAI, Anthropic, Gemini, OpenRouter, OpenAI-compatible,
  Ollama): the prompt, conversation history, attached images/PDF/text you add,
  and tool results are sent to the endpoint you configured. Endpoints must use
  HTTPS; plain HTTP is only accepted for loopback hosts (`localhost`,
  `127.0.0.0/8`, `::1`) such as a local Ollama server. API keys are stored as
  vault secrets, bound to the base URL they were entered for (changing the URL
  invalidates the key), and are never written to preferences, logs, chat files
  or database backups.
- **Web search** (off by default): when enabled, your message is sent to the
  configured search engine (Brave, Tavily, SearXNG or a custom endpoint). Search
  results are added to the prompt and cited in the reply.
- **MCP servers** (off by default): the model may call tools exposed by the MCP
  servers you configured. Tool arguments and results are exchanged with those
  servers. Header and OAuth credentials live in the vault; MCP settings are
  stored in the sealed AI config, not in the database, so they are excluded from
  backups. Nothing executes while the MCP switch is off.
- **CLI providers** (off by default): Codex, Claude, Grok, OpenCode or Cursor
  run as child processes with built-in tools, shell, file writes and MCP denied
  by default, in a per-reply temporary session directory that is deleted
  afterwards.
- **Quick Actions** (off by default): capture the current selection in the
  foreground app and send it to the configured model (or local Ollama). On
  Windows this uses UI Automation, falling back to a saved/restored Ctrl+C; on
  macOS it uses Accessibility with a Cmd+C fallback and refuses Secure Event
  Input; on Linux it reads the X11 PRIMARY selection with a clipboard fallback
  (Wayland background capture is unsupported). Password fields and secure
  input are excluded where the OS exposes them.

Chat history and AI settings are sealed through the vault and stored under
`ai/` in the profile directory; they are not part of the main database and are
excluded from database backups. You can clear chat history in Settings → AI.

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
  proof; do not rely on them. Password managers and keychain apps are excluded by
  default, and you can exclude any additional application in Clipboard settings.
- Optional OCR runs entirely on-device: Windows uses the installed
  `Windows.Media.Ocr` language pack and `Windows.Data.Pdf`; macOS/Linux use a
  local `tesseract`/`pdftotext`/`pdftoppm` installation when present. Extracted
  text is stored only inside the sealed clipboard item envelope, is never sent
  anywhere, and can be copied with `Copy Text`. Turning OCR off stops and
  cancels background OCR work.
- Ansa suppresses its own copy/paste writes so they are not re-captured; the
  replay marker is in-memory only. Automatic-paste outcomes without destination
  evidence remain `Unverified` and are shown honestly.
- Database backups omit device-local clipboard state: the OCR opt-in, capture
  pause flag and private-mode flag are not included in backups.
- Deleting `%LOCALAPPDATA%\Ansa\alpha` deletes the history permanently. There is
  no cross-machine or cross-user recovery.

## Snippets and scripts

Snippets are plain text stored in the local database — they are not encrypted, so
do not store secrets in them. Scripts are files on disk, executed with your
privileges and **not sandboxed**. Ansa shows the command before it runs it and
asks for confirmation for consequential actions, but it cannot contain what a
script you wrote does.

## Extensions

Official extensions are not preinstalled: you install them on demand from
`useansa/extensions` through **Extensions → Browse Extensions**, and can
disable them per extension. Each extension is a self-contained folder in that
repository containing Rust source and a SHA-256-pinned `extension.wasm`.
Ansa runs that WebAssembly in a no-import sandbox with bounded memory,
instructions and JSON I/O; the host — not the sandbox — performs clipboard,
URL/media, OAuth/vault, HTTP and `brew` actions after validating the plugin's
declared permissions and allowed hosts. Third-party manifests loaded from
`extensions/*.json` are disabled until you enable them from the Extensions
surface; manifests can only describe opening an HTTPS URL or copying text and
are never executed as code. Extension queries and results are not persisted or
logged. The extension state written to disk is the enabled/disabled map, saved
Color Picker favorites and the one-time Spotify login-prompt dismissal flag in
`extensions/state.json`; installed official packages are stored as JSON under
`extensions/catalog/`. A Spotify login adds one sealed secret under
`vault/secrets/ansa-spotify-oauth.sealed`. Catalog, GitHub and Spotify API and
login requests are described above; see [docs/extensions.md](docs/extensions.md)
for the full schema, network table and trust model.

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
- no background update check (see the release notes)
- no access to your documents, e-mail, calendar or browser history

## Data you may want to delete

| Goal | Action |
|---|---|
| Remove everything | Delete `%LOCALAPPDATA%\Ansa\alpha`, then uninstall |
| Keep settings, drop clipboard history | Delete `blobs/` inside that directory |
| Remove the Spotify login only | Choose **Log out of Spotify** in the Spotify hub (deletes the vault secret), or delete `vault/secrets/ansa-spotify-oauth.sealed` |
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

Open an issue at <https://github.com/useansa/ansa/issues>. Do not include
clipboard contents, secrets or private paths in a public issue.
