# Extensions

ansa ships a declarative extension host with four first-party extensions modeled on the Raycast extensions for Color Picker, Spotify Player, GitHub and Brew: **Color Picker**, **Spotify**, **GitHub** and **Homebrew**. You can also add your own command extensions as JSON manifests. Everything works on Windows, macOS and Linux; the platform-dependent pieces are the OS URL/app-link/media handlers and whether Homebrew / playerctl / Spotify / `gh` are installed.

## Quick start

| What you type | What happens |
|---|---|
| `extensions` or `ext` | Open the Extensions manager |
| `color #ff6600`, `color rgb(255, 102, 0)`, `color tomato` | Convert, name and vary a color; Enter copies the selected format |
| `spotify` | Playback controls (Play/Pause, Next, Previous) plus open rows for Spotify, web player, Liked Songs and Your Library |
| `spotify Daft Punk` / `spotify tracks Daft Punk` | Search Spotify in the app/web player, or live via the Spotify Web API when credentials are configured |
| `github` | Your GitHub command hub: My Pull Requests, My Issues, Notifications, My Repositories and browser shortcuts |
| `github ansalabs/ansa`, `github @user`, `github rust launcher` | Quick-open rows, or a live repository search from the GitHub API |
| `github issues memory leak`, `github prs fix`, `github users torvalds`, `github code unsafe` | Scoped GitHub searches (auto-fetch via API) |
| `github notifications`, `github my prs`, `github my issues`, `github my repos` | Load those lists from the GitHub API |
| `brew` | Homebrew hub: Installed Formulae/Casks, Review Upgrades, Update, Upgrade All, Doctor, Clean Up |
| `brew wget`, `brew install wget`, `brew installed`, `brew upgrades`, `brew search http server` | Search, install, inspect, manage and review Homebrew packages |

The trailing space matters for direct triggers: typing just `spotify` still searches your apps and shows a `Spotify` extension command in the results. Once you type `spotify `, the Extensions surface opens and the rest of the query is scoped to Spotify. Inside the surface, Enter runs the selected row and `Ctrl+K` opens the Actions popup (with the same Raycast-like list/detail/actions layout as the rest of ansa). `Esc` or Back returns to root search.

The Extensions manager lists every installed extension with its enabled state, description, commands and permissions. Press Enter on a disabled extension (or choose **Enable Extension** in Actions) to enable it. **Reload** re-reads manifests and state from disk.

Lists are grouped into Raycast-style sections, rows carry a badge on the right (`HEX`, `OKLCH`, `TRACK`, `REPO`, `PR`, `FORMULA`, `SEARCH`, …), colors show a real swatch, and the preview pane shows detailed metadata, a "More actions" line, and `Ctrl+K` for secondary actions.

## Built-in extensions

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
- **Catalog search:** set `ANSA_SPOTIFY_CLIENT_ID` and `ANSA_SPOTIFY_CLIENT_SECRET` (Spotify Developer app with Client Credentials; no user login). Typing in the surface then searches the Spotify Web API after a short debounce and shows real **Tracks, Albums, Artists and Playlists** rows grouped by section. Enter opens the item in the Spotify app (`spotify:track:…`); `Ctrl+K` offers **Open in Web Player** and **Copy Spotify URL**. Prefix with `tracks`, `albums`, `artists` or `playlists` to narrow the search.
- Without credentials, searches open the Spotify app or web player search and show a tip about the environment variables.
- If the app link has no registered handler, ansa reports the error and the web-player row remains available.

Not implemented from the Raycast extension: user OAuth (Your Library listing, Queue, Devices, Like/Dislike, Add to Playlist), in-ansa Now Playing state, Spotify Connect volume/shuffle/repeat controls, lyrics, queue and AI playlist generation. Client Credentials only search public catalog metadata.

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
| `keywords` | Up to 6 root triggers, each 2–24 lowercase letters/digits/`-`, unique and not equal to the id. Built-in triggers win conflicts (the conflicting keyword is dropped with a warning). |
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

- **Third-party extensions are data, not code.** A manifest can only describe `open_url` (HTTPS) and `copy` actions. There is no script engine, no shell, no filesystem API, no network API, no storage access, and no way to construct `Run`, `Remote`, `Media` or `OpenUri` actions. Unknown action types and unknown fields fail validation.
- **No ambient privilege.** Enabling a manifest cannot cause anything to run automatically. Each command only executes on an explicit Enter or click, and the preview shows the exact URL or text first.
- **Built-ins are first-party reviewed code.** Only built-ins can use `Run` (Homebrew via direct argv), `OpenUri` (Spotify via an allowlisted scheme), `Media` (fixed OS playback commands) and `Remote` (typed GitHub/Spotify API requests). `open_uri` refuses web, file, script and settings schemes even if a caller lists them, and only allows an explicit allowlist (currently `spotify`).
- **No shell interpolation.** Homebrew arguments are validated tokens passed as an argv vector to the supervised process runner. The preview shows the exact command; mutating actions are explicit rows.
- **Bounded and fail-soft.** Manifests, commands, keywords, titles, URLs, copied text, results, console lines, parsed stdout and queries all have fixed limits. Bad manifests are skipped with warnings. Extension output is truncated before rendering. API responses are bounded (4 MiB), timeouts are short (4 s connect, 10 s request), and API failures keep local fallback rows available.
- **Teardown.** Leaving the Extensions surface, disabling an extension, or pressing Esc cancels a running Homebrew process tree. In-flight API responses that no longer match the current extension/query/request id are ignored.

### Network requests

Root search and all non-network features remain local. The first-party GitHub and Spotify extensions can make outbound requests, only from inside those extensions:

| Extension | Endpoint | When | What is sent |
|---|---|---|---|
| GitHub | `api.github.com` search and user/notification/repository endpoints | Typing a search in `github ` (after 350 ms) or choosing a fetch row | Search text (and token, if available) in request headers |
| Spotify | `accounts.spotify.com/api/token`, `api.spotify.com/v1/search` | Typing a non-link search in `spotify ` when client credentials are set | Client id/secret (to Spotify's token endpoint) and search text |

- GitHub token sources: `ANSA_GITHUB_TOKEN`, otherwise the output of `gh auth token`. The token is held in process memory only; a CLI token is cached for 5 minutes.
- Spotify credentials: `ANSA_SPOTIFY_CLIENT_ID` and `ANSA_SPOTIFY_CLIENT_SECRET`. The Client Credentials access token is cached in memory for at most 50 minutes and never written to disk.
- API responses are treated as untrusted display text; only fixed HTTPS API URLs are requested.
- No query, token, response or result is logged or persisted by the extension host.
- Third-party manifests cannot make any request; they can only open links when you press Enter.

## Data written

| Path | Contents |
|---|---|
| `<data_dir>/extensions/*.json` | User manifests you place there; ansa reads them but never modifies or deletes them. |
| `<data_dir>/extensions/state.json` | `{ "schema_version": 1, "enabled": { "<id>": true/false }, "saved_colors": [{ "hex": "#FF6600", "name": "Orangered" }] }`. |

Built-in extensions need no files. They are enabled until you turn them off.

## Platform requirements

| Capability | Windows | macOS | Linux |
|---|---|---|---|
| Open HTTPS links | `ShellExecuteW` | `NSWorkspace` | `xdg-open` after handler check |
| Open `spotify:` app links | `ShellExecuteW` (Spotify app) | `NSWorkspace` (Spotify app) | `xdg-open` after `x-scheme-handler/spotify` check |
| Spotify media controls | `keybd_event` media virtual keys | Spotify AppleScript via `osascript` | `playerctl` (install separately) |
| Homebrew | native `brew.exe` on PATH if present | `/opt/homebrew`, `/usr/local`, Homebrew on PATH | `/home/linuxbrew/.linuxbrew`, `~/.linuxbrew`, Homebrew on PATH |
| GitHub token | `ANSA_GITHUB_TOKEN` or `gh auth token` | same | same |

## Code map

- `crates/extensions/` (`ansa-extensions`): manifest schema/validation, template helpers, Color Picker parser/conversions/names, GitHub URL builder and API parsers, Spotify URL/search/token parsers, Homebrew argv builder and output parsers, extension host, state/favorites persistence and root-search commands. No UI or platform dependencies; 54 unit tests.
- `crates/ui-rune/src/extensions.rs`: desktop mode state, triggers, manager/detail actions, OS/app/media handoff, clipboard copy, supervised Homebrew runs, loader/console handling, debounced remote scheduling and result application.
- `crates/ui-rune/src/extensions_remote.rs`: bounded GitHub/Spotify API workers (reqwest blocking on spawned threads), token resolution and caching.
- `crates/ui-rune/src/views/launcher.rs`: `extensions_surface`, manager preview, sectioned result list, swatches, result preview and console pane. All per-result actions live in the Actions popup, matching the rest of ansa.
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

The interaction smoke (`ansa-desktop.exe --interaction-smoke-test`) opens the Extensions manager, checks the `extensions` prefix, exercises `color #ff6600`, verifies that the Actions popup exposes **Save Color**, executes it, and confirms the favorite is stored. Network calls are not part of the smoke.