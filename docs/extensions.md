# Extensions

ansa ships a sandboxed WebAssembly extension runtime plus declarative JSON manifest support. Official extensions live in a separate repository, [useansa/extensions](https://github.com/useansa/extensions), with one self-contained folder per extension: **Color Picker**, **Spotify**, **GitHub** and **Homebrew**. Each folder contains its own Rust source and a compiled `extension.wasm`. They are not preinstalled; open `extensions` and choose **Browse Extensions** to install only the ones you need. You can also add your own command extensions as inert JSON manifests. Everything works on Windows, macOS and Linux; the platform-dependent pieces are the OS URL/app-link/media handlers and whether Homebrew / playerctl / Spotify / `gh` are installed.

## Quick start

| What you type | What happens |
|---|---|
| `extensions` or `ext` | Open the Extensions manager; choose **Browse Extensions** to install official extensions from useansa/extensions |
| `color #ff6600`, `color rgb(255, 102, 0)`, `color tomato` | Convert, name and vary a color; Enter copies the selected format |
| `spotify` | Playback controls, open rows, and **Log in with Spotify** / account / logout rows |
| `spotify Daft Punk` / `spotify tracks Daft Punk` | Search Spotify in the app/web player, or live via the Spotify Web API when logged in or client credentials are configured |
| `github` | Your GitHub command hub: My Pull Requests, My Issues, Notifications, My Repositories and browser shortcuts |
| `github ansalabs/ansa`, `github @user`, `github rust launcher` | Quick-open rows, or a live repository search from the GitHub API |
| `github issues memory leak`, `github prs fix`, `github users torvalds`, `github code unsafe` | Scoped GitHub searches (auto-fetch via API) |
| `github notifications`, `github my prs`, `github my issues`, `github my repos` | Load those lists from the GitHub API |
| `brew` | Homebrew hub: Installed Formulae/Casks, Review Upgrades, Update, Upgrade All, Doctor, Clean Up |
| `brew wget`, `brew install wget`, `brew installed`, `brew upgrades`, `brew search http server` | Search, install, inspect, manage and review Homebrew packages |

The trailing space matters for direct triggers: typing just `spotify` still searches your apps and shows a `Spotify` extension command in the results once Spotify is installed. Once you type `spotify `, the Extensions surface opens and the rest of the query is scoped to Spotify. Inside the surface, Enter runs the selected row and `Ctrl+K` opens the Actions popup (with the same Raycast-like list/detail/actions layout as the rest of ansa). `Esc` or Back returns to root search.

The Extensions manager lists every installed extension with its enabled state, description, commands and permissions. Row 0 is **Browse Extensions**, which opens the official catalog from `useansa/extensions`; press Enter on an entry to download and install its package folder. Installed packages are enabled immediately and appear in the manager, where Enter opens them and Actions can enable/disable them. **Reload** re-reads installed packages, local manifests and state from disk.

Lists are grouped into Raycast-style sections with counts; rows use a leading icon or color dot, inline metadata and a right-side action/type label (`Copy`, `Open`, `Track`, `Repository`, `Pull Request`, `Login`, …). The footer shows the active extension and primary action plus `Actions`, and `Ctrl+K` opens secondary actions.

## Official extensions (installed from useansa/extensions)

Each extension is its own folder in [useansa/extensions](https://github.com/useansa/extensions) with its own `Cargo.toml`, Rust `src/`, compiled `extension.wasm`, `extension.json` package manifest and README; no folder depends on another extension. The root `index.json` is the catalog.

Official extensions are **real installable code**: ansa downloads the package manifest and its SHA-256-pinned WebAssembly binary into `<data_dir>/extensions/catalog/<id>.json` and `<id>.wasm`, then runs the plugin inside the pure-Rust `wasmi` interpreter. Plugins have **no WASM imports** — they cannot access the filesystem, network, processes, clock or host APIs directly. They exchange bounded JSON with the host and return action/remote descriptors; ansa validates every action against the package's declared permissions (`open_links`, `open_app_links`, `clipboard`, `media_controls`, `state`, `spotify_account`, `run_local_commands`, `network`) and `allowed_hosts` before anything reaches the OS. OAuth, the credential vault, HTTP transport, URL/clipboard/media handoff and the supervised argv-only Homebrew runner are host capabilities mediated outside the sandbox.

### Color Picker (`color`, `colour`, `colors`, `colours`, `hex`, `palette`)

Modeled on [thomas/color-picker](https://www.raycast.com/thomas/color-picker).

- Parses `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, bare 3/6-digit hex, `rgb()`/`rgba()`, `hsl()`/`hsla()` and all **148 CSS named colors**.
- Empty query: **Saved Colors** first, then a preset palette.
- Valid color: **Formats** section with copyable HEX, CSS `rgb()`, `hsl()`, `hsv()`, `hwb()`, `cmyk()` and `oklch()`; a **Name** section with the exact or closest CSS color name (copyable); and a **Variations** section with tints, shades and a complementary color.
- Preview details show RGB/HSL/HSV/HWB/CMYK/OKLCH values and contrast ratios against white and black.
- `Ctrl+K` on any color offers **Save Color** or **Remove from Favorites**. Saved colors persist in `<data_dir>/extensions/state.json` (`saved_colors`) and appear at the top of the empty Color Picker list.
- Alpha in input is accepted and ignored by this basic RGB picker.

Not implemented from the Raycast extension: full-screen eyedropper, in-app color wheel, AI color generation, menu-bar favorite access, color groups.

### Spotify (`spotify`)

Modeled on [mattisssa/spotify-player](https://www.raycast.com/mattisssa/spotify-player).

- **Playback:** the hub offers Play/Pause, Next Track and Previous Track. These use the operating system's media integration, not a Spotify login:
  - Windows: standard media virtual keys (`keybd_event`), received by whichever app owns the active media session.
  - macOS: fixed Spotify AppleScript commands through `/usr/bin/osascript`; Spotify must be installed and macOS may ask for Automation permission.
  - Linux: `playerctl play-pause|next|previous`; install `playerctl` and run an MPRIS-compatible player such as Spotify.
- **Open:** Open Spotify (`spotify:`), Open Spotify web player, Liked Songs and Your Library (web player URLs).
- **Links:** recognizes `spotify:` URIs and `https://open.spotify.com/...` track, album, playlist, artist, episode, show and audiobook links; offers app, web and copy-URI results.
- **Login:** the first time you open `spotify ` after installation/enabling, ansa shows a one-time **Log in with Spotify** prompt (with **Log in** and **Not now**). Dismissal/answer is persisted in `extensions/state.json`, while the **Log in with Spotify** row always stays available in the **Account** section.
  - Create a Spotify Developer app and register a loopback redirect URI such as `http://127.0.0.1:8888/callback`. `127.0.0.1` is required (Spotify does not accept `localhost`). Set `ANSA_SPOTIFY_CLIENT_ID` to that app's public Client ID; the Client Secret is **not** needed for login. `ANSA_SPOTIFY_REDIRECT_URI` can override the configured loopback URI/path (default path `/callback`).
  - ansa binds an ephemeral port on `127.0.0.1` and sends Spotify the matching loopback `redirect_uri`; Spotify's PKCE loopback rule accepts any port when the path matches your registered URI. It opens Spotify's Authorization Code + PKCE page in your browser (scopes: `user-read-private user-read-email`), validates the one-time `state`, and exchanges the code automatically. No copy/paste of tokens is required.
  - The access token, refresh token, expiry and display name are sealed in the shared OS credential vault under alias `ansa-spotify-oauth` (DPAPI on Windows, Keychain on macOS, Secret Service on Linux). Tokens are never written to plaintext files, logs or preferences. Access tokens refresh automatically; changing or removing the public client id lets you log out and log in again.
  - The hub then shows **Signed in as {name}**, **Open Account** and **Log out of Spotify**. Logout deletes the vault secret immediately.
  - Login runs in the background with a 3-minute callback timeout; Esc leaves the surface while the login listener waits, and a completion notice appears when it finishes.
- **Catalog search:** typing in the surface searches the Spotify Web API after a short debounce and shows real **Tracks, Albums, Artists and Playlists** rows grouped by section. A stored Spotify login is preferred; without one, set `ANSA_SPOTIFY_CLIENT_ID` and `ANSA_SPOTIFY_CLIENT_SECRET` for app-only Client Credentials search. Enter opens the item in the Spotify app (`spotify:track:…`); `Ctrl+K` offers **Open in Web Player** and **Copy Spotify URL**. Prefix with `tracks`, `albums`, `artists` or `playlists` to narrow the search.
- Without a login or credentials, searches open the Spotify app or web player search and show a tip in the hub.
- If the app link has no registered handler, ansa reports the error and the web-player row remains available.

Not implemented from the Raycast extension: in-ansa Your Library/Queue/Devices listings, Like/Dislike, Add to Playlist, Now Playing state, Spotify Connect volume/shuffle/repeat controls, lyrics and AI playlist generation. Login currently unlocks authenticated catalog search and profile display.

### GitHub (`github`, `gh`)

Modeled on [raycast/github](https://www.raycast.com/raycast/github).

- **Hub (empty query):**
  - **Your GitHub:** My Pull Requests, My Issues, Notifications, My Repositories — loaded from the GitHub REST API. Requires a token.
  - **Open in browser:** GitHub home, Notifications, Your pull requests, Your issues, Trending, New repository.
- **Quick open (local, no request):** `owner/repo`, `owner/repo#123`, pasted `github.com` URLs and `@username`. The repository row's `Ctrl+K` actions include Copy Clone URL, Open Issues and Open Pull Requests.
- **Search (auto-fetched from the API after a 350ms debounce):**
  - plain text searches repositories;
  - `issues <term>`, `prs <term>`, `users <term>`, `code <term>` scope the search;
  - `notifications`, `my prs`/`pulls`, `my issues`, `my repos` load those personal lists directly.
- **Results:** sections, badges (`REPO`, `PR`, `ISSUE`, `USER`, `CODE`, `UNREAD`), metadata in the row subtitle and full details in the preview (stars, forks, language, topics, clone URL for repositories; repo/state/author/comments/labels for issues and PRs; repository/type/reason/date for notifications).
- **Actions:** Enter opens the item in the browser; `Ctrl+K` copies clone URLs/references, opens repository issues/pulls/pages, or copies target text.
- **Token resolution:** `ANSA_GITHUB_TOKEN` first, otherwise `gh auth token` when GitHub CLI is installed and signed in. A successful CLI token is cached in memory for 5 minutes and never written to disk. Public searches work without a token but are rate-limited by GitHub; personal lists and code search need a token.
- If the API fails (offline, rate limit, bad token), the surface keeps a retry row and browser fallback rows, and shows the error in the preview/status line.

Not implemented from the Raycast extension: OAuth login flow, creating/merging/commenting on PRs or issues, branches/releases/repositories creation, workflow dispatch, cloning and opening in an IDE (only copying the clone URL), ZIP download, discussions/projects/packages and menu-bar stats.

### Homebrew (`brew`, `homebrew`)

Modeled on [nhojb/brew](https://www.raycast.com/nhojb/brew).

- Locates `brew` on `PATH` and, on macOS/Linux, also checks `/opt/homebrew/bin/brew`, `/usr/local/bin/brew`, `/home/linuxbrew/.linuxbrew/bin/brew`, `/opt/local/bin/brew` and `~/.linuxbrew/bin/brew`. Windows only finds a native `brew.exe` on `PATH`; Homebrew installed inside WSL is not reachable from native Windows ansa and the extension says so, offering brew.sh instead.
- **Hub (empty query):**
  - **Packages:** Installed Formulae, Installed Casks, Review Upgrades.
  - **Maintenance:** Update Homebrew, Upgrade All Packages, Run Homebrew Doctor, Clean Up.
  - **Open:** Browse formulae, Open brew.sh.
- **Live lists:** `brew list --versions` / `brew list --cask --versions` and `brew outdated` run through ansa's supervised script runner (direct argv, no shell), stream into the console, and on a clean exit are parsed into interactive rows:
  - installed rows show version(s) and kind; Enter runs `brew info <name>`; `Ctrl+K` offers Upgrade, Uninstall and Open Homebrew Page;
  - upgrade rows show the version transition; Enter runs `brew upgrade <name>`; `Ctrl+K` offers Show Info, Uninstall and Open Homebrew Page.
- **Search:** `brew search <term>` is parsed into **Formulae** and **Casks** sections. Enter runs `brew info <name>`; `Ctrl+K` offers Install (`brew install <name>` or `brew install --cask <name>`) and Open Homebrew Page.
- **Direct commands:** `brew install <pkg…>`, `brew uninstall <pkg>`, `brew info <pkg>`, `brew search <term>`, `brew upgrade [pkg…]`, `brew update`, `brew list`, `brew outdated`/`brew upgrades`, `brew doctor`, `brew cleanup`, `brew autoremove`.
- Formula names and search terms are validated; flags and shell metacharacters are rejected by the convenience parser. Output streams into the console pane; Esc or Actions → Cancel stops the process tree. The exact command is always shown before Enter runs it.

Not implemented from the Raycast extension: taps, services, vulnerabilities, adopt-apps, cask zap, upgrade dry-run preview, menu-bar widget, fixed/always-skip lists and full cache management. Homebrew runs in-process output console rather than a terminal window.

## User-installed manifests

Drop a `.json` file into the extensions directory inside your ansa data directory:

- Windows: `%LOCALAPPDATA%\Ansa\alpha\extensions\`
- macOS: `~/Library/Application Support/Ansa/alpha/extensions/`
- Linux: `$XDG_DATA_HOME/Ansa/alpha/extensions/` or `~/.local/share/Ansa/alpha/extensions/`
- With `ANSA_DATA_DIR` set: `$ANSA_DATA_DIR/extensions/`

Then open `extensions` and choose **Reload** (or restart ansa). New manifests load **disabled** until you enable them, so you can inspect their commands and permissions first. `enabled` choices and saved colors are stored in `extensions/state.json`.

Example `wikipedia.json`:

```json
{
  "schema_version": 1,
  "id": "wikipedia",
  "name": "Wikipedia",
  "version": "1.0.0",
  "description": "Search Wikipedia in your browser.",
  "author": "you",
  "icon": "link",
  "keywords": ["wiki"],
  "commands": [
    {
      "id": "search",
      "title": "Search Wikipedia for {query}",
      "subtitle": "Open Wikipedia search in your browser",
      "keywords": ["encyclopedia"],
      "requires_query": true,
      "action": {
        "type": "open_url",
        "url": "https://en.wikipedia.org/w/index.php?search={query}"
      }
    },
    {
      "id": "copy-link",
      "title": "Copy Wikipedia link for {query}",
      "subtitle": "Copy a searchable link",
      "action": {
        "type": "copy",
        "text": "https://en.wikipedia.org/wiki/Special:Search?search={query}"
      }
    }
  ]
}
```

### Manifest reference

| Field | Rules |
|---|---|
| `schema_version` | Must be `1`. Unknown versions are rejected. |
| `id` | 1–32 lowercase ASCII letters, digits or `-`. Unique; `manage`, `extension`, `extensions`, `ext` are reserved. |
| `name` | 1–48 single-line characters. |
| `version` | 1–20 ASCII letters, digits or `. + - _`. |
| `description` | 1–160 single-line characters. |
| `author` | Optional, 1–48 single-line characters. |
| `icon` | Optional hint (`palette`, `play`, `code`, `terminal`, `link`, `copy`, `doc`, `search`, `info`); unknown hints use the generic extension icon. |
| `keywords` | Up to 6 root triggers, each 2-24 lowercase letters/digits/`-`, unique and not equal to the id. Official extension triggers win conflicts (the conflicting keyword is dropped with a warning). |
| `commands` | 1–24 commands. |
| `commands[].id` | Lowercase slug, unique within the manifest. |
| `commands[].title` | 1–64 single-line characters; may contain `{query}`. |
| `commands[].subtitle` | Optional, up to 120 single-line characters; may contain `{query}`. |
| `commands[].keywords` | Optional, up to 4 filter words. |
| `commands[].requires_query` | Optional boolean (default `false`); hides the command while the query is empty. |
| `commands[].action` | `{ "type": "open_url", "url": "https://…{query}…" }` or `{ "type": "copy", "text": "…{query}…" }`. |

Template rules:

- `{query}` is the only placeholder. Unmatched braces or other placeholder names are rejected at load time.
- In `open_url`, `{query}` is percent-encoded (spaces become `%20`) and the expanded URL must be `https://` with no whitespace, control characters, credentials or backslash. URLs are limited to 512 characters in the template and 2,048 after expansion.
- In `copy`, `{query}` is inserted verbatim (trimmed); copied text is limited to 2,048 characters.
- In `title`/`subtitle`, `{query}` is inserted as display text, truncated to 48 characters.
- Unknown JSON fields are rejected, so a misspelled field fails loudly instead of being ignored.

Limits: manifests are at most 32 KiB, at most 32 manifest files are loaded, and every query is bounded to 256 characters before an extension sees it.

Malformed manifests, duplicate ids, trigger conflicts, oversized files and unreadable state are non-fatal: they appear as warnings in the Extensions manager and status line, and the launcher keeps running.

## Security, network and privacy model

The extension runtime is deliberately **not** a general-purpose plugin runtime.

- **Third-party manifests are data, not code.** A user JSON manifest can only describe `open_url` (HTTPS) and `copy` actions. There is no script engine, no shell, no filesystem API, no network API, no storage access, and no way to construct `Run`, `Remote`, `Media` or `OpenUri` actions. Unknown action types and unknown fields fail validation.
- **Official extensions are sandboxed WebAssembly, not native plugins.** Only installed catalog packages with `runtime: "wasm"` execute code. A plugin binary is pinned by SHA-256, compiled by `wasmi`, and instantiated in a store with **zero imports**, a 32 MiB linear-memory limit, 25 million instruction fuel, and bounded JSON input (128 KiB) and output (512 KiB). It cannot call the host directly or perform I/O; it returns inert JSON results whose fields and actions are validated and permission-checked by the host. Action capabilities are `open_url` (HTTPS), `open_uri` (allowlisted `spotify:`), `copy`, `media` (four fixed OS commands), `save_color` (state), `spotify_login`/`spotify_logout`, `run` (only `brew` argv via the supervised runner), and `remote` (host-mediated HTTPS GET restricted to the package's `allowed_hosts`; GitHub tokens only to `api.github.com`, Spotify tokens only to `api.spotify.com`). Unknown runtimes, permissions, hosts, unsafe folder paths and oversized or hash-mismatched binaries are rejected.
- **No ambient privilege.** Installing does not run anything until you open an extension or press Enter on a row. Plugin output is validated before the UI renders it; a plugin cannot grant itself a permission it did not declare.
- **No shell interpolation.** Homebrew arguments are validated tokens passed as an argv vector to the supervised process runner; plugins can only request the `brew` program. The preview shows the exact command; mutating actions are explicit rows.
- **Bounded and fail-soft.** Manifests, commands, keywords, titles, URLs, copied text, results, console lines, parsed stdout and queries all have fixed limits. Bad manifests/packages are skipped with warnings. Plugin output is bounded and truncated before rendering. API responses are bounded (4 MiB), token/profile responses are bounded (64 KiB), timeouts are short (4 s connect, 10 s request), callback HTTP requests are capped at 8 KiB with a 2 s read timeout and a 3-minute login deadline, and API failures keep local fallback rows available.
- **Teardown.** Leaving the Extensions surface, disabling an extension, or pressing Esc cancels a running Homebrew process tree. In-flight API responses that no longer match the current extension/query/request id are ignored.

### Network requests

Root search and all non-network features remain local. WebAssembly plugins have no network imports; the host performs outbound requests only when a plugin returns a validated remote descriptor and the package declares `network` with a matching `allowed_hosts` entry:

| Extension | Endpoint | When | What is sent |
|---|---|---|---|
| Extension catalog | `raw.githubusercontent.com/useansa/extensions/main/index.json`, `.../<folder>/extension.json` and `.../<folder>/extension.wasm` | Opening **Browse Extensions** or pressing Enter on an uninstalled entry | No user data; plain GETs for catalog/package JSON and the pinned WASM binary. `ANSA_EXTENSIONS_CATALOG_URL` can override the index URL for tests or a mirror (HTTPS or loopback HTTP only) |
| GitHub | `api.github.com` search and user/notification/repository endpoints | Typing a search in `github ` (after 350 ms) or choosing a fetch row; request descriptor comes from the plugin, host checks `allowed_hosts` | Search text (and token, if available) in request headers |
| Spotify login | `accounts.spotify.com/authorize`, loopback `/callback` (browser redirect), `accounts.spotify.com/api/token`, `api.spotify.com/v1/me` | Choosing **Log in with Spotify** | Public client id, PKCE challenge, requested scopes and state in the browser URL; authorization code + PKCE verifier to the token endpoint; bearer token to `/v1/me` to read the display name |
| Spotify search | `api.spotify.com/v1/search`; `accounts.spotify.com/api/token` for refresh/app tokens | Typing a non-link search in `spotify ` when logged in or client credentials are set; host checks `allowed_hosts` | Search text; bearer user token (or Client Credentials token); refresh token only when refreshing an expired login |

- Catalog responses are bounded (256 KiB index, 32 KiB package), validated as strict JSON with unknown fields denied, and never executed. Package paths must be exactly `<folder>/extension.json` with a single lowercase folder name; a package cannot reference another extension's files. Installed packages are stored as plain JSON under `extensions/catalog/`.
- GitHub token sources: `ANSA_GITHUB_TOKEN`, otherwise the output of `gh auth token`. The token is held in process memory only; a CLI token is cached for 5 minutes.
- Spotify login uses Authorization Code + PKCE with a public `ANSA_SPOTIFY_CLIENT_ID`, no client secret, and an explicit `127.0.0.1` loopback HTTP redirect on an ephemeral port with the configured path. The callback server accepts only that path, requires the exact one-time state, and is dropped after success, failure or the 3-minute timeout.
- Spotify login tokens are sealed by `ansa-vault` in `<data_dir>/vault/secrets/ansa-spotify-oauth.sealed` (DPAPI/Keychain/Secret Service; no plaintext fallback). Logout deletes that secret. The extension host itself stores only the non-secret display label in memory.
- Client Credentials: `ANSA_SPOTIFY_CLIENT_ID` and `ANSA_SPOTIFY_CLIENT_SECRET`. The app-only access token is cached in memory for at most 50 minutes and never written to disk.
- API responses are treated as untrusted display text; only fixed HTTPS API URLs are requested (plus the configured loopback callback listener).
- No query, token, response or result is logged or persisted by the extension host.
- Third-party manifests cannot make any request or start login; they can only open links or copy text when you press Enter.

## Data written

| Path | Contents |
|---|---|
| `<data_dir>/extensions/*.json` | User manifests you place there; ansa reads them but never modifies or deletes them. |
| `<data_dir>/extensions/catalog/<id>.json` | Installed official package manifests downloaded from `useansa/extensions`; ansa writes these when you install and reads them on startup. |
| `<data_dir>/extensions/catalog/<id>.wasm` | SHA-256-pinned WebAssembly plugin binary downloaded from the same extension folder; runs with no imports in the `wasmi` sandbox. |
| `<data_dir>/extensions/state.json` | `{ "schema_version": 1, "enabled": { "<id>": true/false }, "saved_colors": [{ "hex": "#FF6600", "name": "Orangered" }], "spotify_login_prompted": true }`. |
| `<data_dir>/vault/` | Shared OS-sealed vault; Spotify login tokens live under the `ansa-spotify-oauth` secret alias only after an explicit login. |

Official extensions are installed only when you choose them; user manifests load disabled until enabled.

## Platform requirements

| Capability | Windows | macOS | Linux |
|---|---|---|---|
| Open HTTPS links | `ShellExecuteW` | `NSWorkspace` | `xdg-open` after handler check |
| Open `spotify:` app links | `ShellExecuteW` (Spotify app) | `NSWorkspace` (Spotify app) | `xdg-open` after `x-scheme-handler/spotify` check |
| Spotify media controls | `keybd_event` media virtual keys | Spotify AppleScript via `osascript` | `playerctl` (install separately) |
| Spotify login | loopback HTTP listener + default browser + OS vault (DPAPI) | loopback HTTP listener + default browser + Keychain | loopback HTTP listener + default browser + Secret Service |
| Homebrew | native `brew.exe` on PATH if present | `/opt/homebrew`, `/usr/local`, Homebrew on PATH | `/home/linuxbrew/.linuxbrew`, `~/.linuxbrew`, Homebrew on PATH |
| GitHub token | `ANSA_GITHUB_TOKEN` or `gh auth token` | same | same |

## Code map

- [`useansa/extensions`](https://github.com/useansa/extensions): one folder per official extension with self-contained Rust source (`src/lib.rs`, local `model.rs`/`templates.rs`) and compiled `extension.wasm`. Color Picker conversions/naming, Spotify query/link/search parsing, GitHub quick-open/API parsing and Homebrew command/output logic live here.
- `crates/extensions/` (`ansa-extensions`): catalog/package schema and SHA-256 validation, `wasmi` plugin runtime with no imports + fuel/memory/output bounds, action permission/host validation, manifest schema/validation, Spotify host OAuth token/profile helpers, Homebrew executable discovery, extension host, catalog install/uninstall, state/favorites persistence and root-search commands. No UI or platform dependencies.
- `crates/ui-rune/src/extensions.rs`: desktop mode state, triggers, manager/detail/store actions, catalog install lifecycle, Spotify login/logout lifecycle, section filtering, OS/app/media handoff, clipboard copy, supervised Homebrew runs, loader/console handling, debounced remote scheduling and result application.
- `crates/ui-rune/src/extensions_remote.rs`: bounded catalog/package/WASM downloads, host-mediated remote HTTP worker for validated plugin descriptors, PKCE generation, loopback OAuth callback listener, vault-sealed Spotify token storage/refresh/logout, token resolution and caching.
- `crates/ui-rune/src/views/extension_ui.rs`: Raycast-style extension rows, section headers/counts, header filter menu, footer primary/Actions pills and Homebrew detail pane.
- `crates/ui-rune/src/views/launcher.rs`: extension manager/store surfaces, manager preview, shell layout, search pill, overlays and host surfaces.
- `crates/platform-api/src/lib.rs` + `mac_native.rs` / `linux_native.rs` / `platform-windows/src/lib.rs` + `win32.rs`: allowlisted `open_uri` app-link handoff and `media_control` playback commands on all three platforms.
- `crates/core/src/action_panel.rs`: `ActionId::ToggleExtension` and `ActionId::ExtensionAction(u8)`.

## Testing

```powershell
cargo test -p ansa-extensions --locked
cargo test -p ansa-platform-api -p ansa-platform-windows --locked
cargo test -p ansa-core --locked
cargo test -p ansa-ui-rune --locked
cargo check -p ansa-platform-api --target x86_64-unknown-linux-gnu --locked
cargo check -p ansa-platform-api --target aarch64-apple-darwin --locked
```

The interaction smoke (`ansa-desktop.exe --interaction-smoke-test`) starts with no extensions installed, installs a real test WebAssembly plugin through the validated catalog-package + SHA-256 path, checks the manager store row, opens the Extensions manager, checks the `extensions` prefix, executes `color #ff6600` plus section filters inside the `wasmi` sandbox, verifies that the Actions popup exposes **Save Color**, executes it, confirms the favorite is stored, checks that the first Spotify open shows the login prompt, verifies dismissal persists, checks the login row and verifies the hub updates from logged-in state. External network calls and a real Spotify account are not part of the smoke; catalog/package validation, PKCE, callback parsing, loopback listener and vault round-trip helpers have unit tests.