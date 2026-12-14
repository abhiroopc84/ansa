# User guide

Everything Ansa does, surface by surface, for `0.1.0-alpha.1` on Windows 11 x64.
If a behaviour is missing here it is probably in
[KNOWN_LIMITATIONS.md](KNOWN_LIMITATIONS.md).

- [Keyboard reference](#keyboard-reference)
- [The window](#the-window)
- [Search](#search)
- [The action panel](#the-action-panel)
- [Home](#home)
- [Applications](#applications)
- [Calculator](#calculator)
- [Emoji](#emoji)
- [Clipboard history](#clipboard-history)
- [Snippets](#snippets)
- [Scripts](#scripts)
- [Window actions](#window-actions)
- [Quicklinks](#quicklinks)
- [Settings](#settings)
- [About](#about)
- [Appearance](#appearance)
- [The command line tool](#the-command-line-tool)
- [Data, backup and reset](#data-backup-and-reset)

## Keyboard reference

| Key | Action |
|---|---|
| `Ctrl+Space` (default) | Show / hide the launcher. Change it with `Start Setup`. |
| `↑` `↓` | Move the selection |
| `Ctrl+P` `Ctrl+N` | Move the selection (same as above) |
| `Page Up` `Page Down` | Move by a page |
| `Alt+Home` `Ctrl+Home` | First result |
| `Alt+End` `Ctrl+End` | Last result |
| `Enter` | Run the selected result |
| `Ctrl+K` | Open the action panel for the selection |
| `Tab` / `Shift+Tab` | Move focus to the footer control and back |
| `Escape` | Close the current layer, then hide the launcher |
| `Ctrl+Shift+T` | Switch light / dark |
| `Ctrl+Shift+G` | Toggle the glass backdrop |
| `Ctrl+Shift+H` | Toggle the home list |
| `Ctrl+Q` | Quit Ansa |

The first/last keys work inside the action panel too. `Escape` only hides the
window when it is at the root layer *and* the global shortcut was registered; if
the shortcut failed, `Escape` keeps the window recoverable instead of stranding
you with no way back.

## The window

The launcher is frameless: no title bar, no window buttons, no border. Rounded
corners are clipped natively on Windows; the shadow belongs to the compositor.

Two window modes:

- **Compact** — the search field plus your favourites strip. Smallest footprint.
- **Expanded** — search field plus the full home list and results.

Typing, opening a panel or entering a feature surface expands the window
automatically; the mode you chose is what it returns to. The setting
*Expand on navigation* decides whether pressing `↓` at the root also expands.

**Glass** is the default material on Windows 11: the compositor blurs the scene
behind the window while text, menus and selected rows stay fully opaque. If
transparency effects are off in Windows, the native layer cannot be created, or
DirectComposition is unavailable, Ansa reports **Glass: Unavailable** and stays
opaque rather than faking it. There is no per-pixel trickery to make the text
translucent.

## Search

One field, one list. Every keystroke re-ranks locally; nothing is sent anywhere.

Ranking is deterministic and tiered: exact match, prefix match, token match, then
fuzzy. Usage and recency adjust results *within* a tier — a frequently used
application cannot outrank an exact match. Local learning can be switched off in
Settings.

Each row carries a type on the right: `Application`, `Command`, `Snippet`,
`Script`, `Clipboard`, `Window`, `Quicklink`. The footer shows the primary action
for the selection (for example `Run Script` or `Open`) and `Actions  Ctrl K`.

Broken shortcuts stay visible with a `refresh required` note instead of
disappearing; running one returns an actionable failure.

## The action panel

`Ctrl+K` opens a searchable second list of what you can do *with* the current
selection, bound to the selection as it was when the panel opened. Available
actions depend on the row:

| Action | What it does |
|---|---|
| **Primary** | The row's default action |
| **Copy** | Copy the row's text (path, command, value) |
| **Favourite / Unfavourite** | Pin it to home, with a stable identity |
| **Move up / Move down** | Reorder favourites in place |
| **Assign alias** | Type an alias so a short word finds the item |
| **Assign hotkey** | Bind a global hotkey to an application or quicklink |
| **Edit script** | Open a script for editing |
| **Reset ranking** | Forget learned usage for the selection |
| **Cancel run** | Stop a running script |
| **Configure / duplicate window command** | Edit a window layout preset |

Type to filter the panel. `Enter` runs the highlighted action; `Escape` back out
without running anything.

## Home

Clear the query and the list becomes home. Four sections, each optional, and
empty ones are never rendered:

- **Active runs** — applications Ansa launched or switched to in this session,
  and scripts it started.
- **Favourites** — in your order, with aliases respected.
- **Suggestions** — learned locally from what you launch.
- **Commands** — a short first-use set so a new install is never an empty box.

`Ctrl+Shift+H` hides/shows the home list. In compact mode, the favourites strip
replaces it.

Favourites persist across restarts. If a favourite's target disappears (an app
was uninstalled), the row is shown as unavailable and can be pruned from
Settings → *Remove unavailable favourites*.

## Applications

Applications come from the Start Menu (`.lnk` shortcuts) and from packaged apps
(AUMIDs). Discovery happens at startup and on *Refresh Applications*.

Launching is deliberate about truth:

| Outcome | Meaning |
|---|---|
| `Launched` | The shell accepted the target and nothing contradicted a start |
| `Switched` | A window for the target was *observed* in the foreground |
| `Denied` | Windows refused activation — the launcher stays open with the reason |
| `Unverified` | The action was dispatched but the result could not be confirmed |
| `Failed` / `NoTarget` | The target is broken or missing; refresh or reinstall the app |

Ansa never reports a switch it did not observe, and a failed launch never hides
the window behind a false success.

## Calculator

A leading `=` asks for arithmetic. Everything else is a search, which is why
`7-Zip` still finds 7-Zip.

```
=12*(3+4)            84
=240*15%             36
=2^10                1024
=10 km to mi         6.21371192237 mi
=1 km + 500 m        1.5 km
=100 f to c          37.7777777778 C
=(1+2)*(3+4)/7       3
=0.1+0.2             0.3
```

Supported: numbers, unary signs, `+ - * /`, postfix `%`, right-associative `^`,
parentheses, and length, mass, time and temperature units. Bounded to 256
characters and 32 nesting levels. Every value above is real output of
`ansa calc`.

Not supported, by design: currencies, dates, time zones, data sizes, variables
and natural language — `15% of 240` is rejected as natural language, so write
`240*15%`. `0.1+0.2` prints `0.3` because results use a documented
12-significant-digit display over finite `f64`; this is not financial arithmetic.

An invalid expression shows a typed error and cannot fall through to launching an
application. `Enter` copies the result to the clipboard; Ansa does not paste it
into another window.

## Emoji

Type `emoji ` and a query: `emoji rocket`. The surface searches a licensed
Unicode 16.0 dataset bundled with the app (139 entries), so it works offline.

`Enter` copies the character and closes the launcher; paste it yourself. Variants
with skin tones are available as separate entries; there is no full variant
picker yet.

## Clipboard history

Type `clipboard`. A split list/detail view: history on the left, a preview of the
selected item on the right, with type filters (text, image, file, link), day
groups and an info panel.

- Records while Ansa runs, through a clipboard listener with a polling fallback.
- **Pause** and **private mode** stop capture; the choice is remembered across
  restarts.
- Items are sealed with Windows DPAPI before they are written to disk; the index
  lives in `clipboard-history/` and the sealed payloads in `vault/`.
- **Links are previewed locally** — Ansa fetches the page's title and artwork
  itself instead of shipping the link anywhere. See [PRIVACY.md](../PRIVACY.md)
  for the exact bounds.
- `Enter` copies the selected item back to the clipboard. Ansa does not claim it
  pasted it into an application; it copies, you paste.
- Items that look like credentials are filtered heuristically. Heuristic, not a
  guarantee.

Images are captured at original resolution. A file-list or image *paste* into
another application is not automated.

## Snippets

Type `snippets`. A split list/detail editor for text you retype: title, keyword,
body, tags.

- `Enter` copies the snippet; paste it where you need it.
- Create, edit, duplicate and delete from the action panel or footer.
- Search matches title, keyword, body and tags.
- Keywords are **search-only**: typing a keyword in another application does not
  expand the snippet.
- Snippet bodies are plain text in the local database and are **not encrypted**.
  Do not store secrets in a snippet.

## Scripts

Type `scripts`. A script is a local command line plus a title, description and
working directory, run on demand with a streamed console.

- `Enter` runs it; the console shows output as it arrives.
- `Escape` or `Cancel run` stops it: a job object on Windows, a process group with
  bounded escalation on Unix.
- Scripts run with **your** privileges and are **not sandboxed**. Only add
  scripts you wrote or reviewed.
- Working directory and command are shown before the first run.
- There is no environment editor and console history is bounded.

## Window actions

Type `windows`. Move, resize, focus, minimise, maximise or close another window
without hunting for it. Layout presets put a window in a named position.

- On Windows the operations go through native Win32 calls; a denied operation is
  reported, not swallowed.
- On X11 the operations use EWMH/ICCCM; on Wayland they depend on the compositor
  and may be refused. Only Windows is natively accepted today.
- Ansa cannot manage its own launcher window this way.

## Quicklinks

A quicklink is a stored URL with a name, so `gh` can open your repository. The
desktop composes quicklinks into search; **authoring is CLI-only in this build**:

```powershell
ansa quicklink import .\links.json --data-dir "%LOCALAPPDATA%\Ansa\alpha"
ansa quicklink list --data-dir "%LOCALAPPDATA%\Ansa\alpha"
ansa quicklink preview <id> --data-dir "%LOCALAPPDATA%\Ansa\alpha" --arg repo=ansa
ansa quicklink export --data-dir "%LOCALAPPDATA%\Ansa\alpha" --out .\links.json
```

Close Ansa before using `--data-dir`: the desktop holds a single-instance lock on
that database. Quicklinks never invoke a shell; a `DefaultApp` opener refuses
executable and unknown extensions, and templated links with unresolved arguments
are deliberately left out of the launcher list instead of launching half-filled.

## Settings

Type `Settings`. The **Integration status** page has two parts.

**Launcher Window** — how Ansa opens and what home shows:

| Row | Effect |
|---|---|
| Compact / Expanded | The window mode Ansa returns to |
| Favourites strip | Show favourites under the field in compact mode |
| Favourites / Suggestions / Commands / Active runs | Toggle each home section |
| Expand on navigation | Whether `↓` at the root expands the window |
| Learn from use | Whether usage and recency affect ranking |
| Root reset | How long the root list keeps its selection: immediately, 15 s, 30 s, 60 s, or remembered |
| Clear learned data | Forget usage and recency |
| Remove unavailable favourites | Prune rows whose target no longer exists |

**Integration** — one true line each for applications, summon, appearance, vault
and storage, plus a short note when something is degraded (for example a hotkey
conflict or a vault that is locked).

## About

Type `About Ansa`. It shows the version, the short description, the license and
links to the repository, documentation, issue tracker, releases, privacy notice
and third-party notices. Nothing there is a placeholder.

## Appearance

- **Theme** — dark by default, Oxocarbon palettes, light theme available.
  `Ctrl+Shift+T` toggles; the choice is per session.
- **Glass** — `Ctrl+Shift+G` toggles the native backdrop without resizing the
  window.
- **Typography** — Geist Sans and Geist Mono are bundled and used throughout.
- **Launch flags** — `--light` starts light, `--opaque` disables translucency for
  one process.

Theme and glass are process-level today; they are not persisted as settings.

## The command line tool

`ansa` exposes the same core without the interface:

```
ansa search <query>             Search Start Menu applications
ansa apps                       List discovered applications
ansa open <stable-id>           Launch or switch, truthfully
ansa calc <expression>          Arithmetic and units
ansa emoji <query> [--limit N]  Licensed emoji dataset
ansa doctor [--data-dir <dir>]  Platform, catalog, storage and dataset status
ansa quicklink …                list / preview / import / export
ansa storage [--data-dir <dir>] [--demo]
ansa onboard --state <path> [--demo]
ansa alpha-smoke [--cycles N]   Deterministic harness
```

`doctor` is a diagnostic, not a read-only inspector: it opens and may migrate the
database you point it at.

## Data, backup and reset

Everything is under `%LOCALAPPDATA%\Ansa\alpha` (or `ANSA_DATA_DIR`).

| Goal | Do this |
|---|---|
| Back up | Close Ansa, copy the whole `alpha` directory |
| Restore | Close Ansa, replace the directory |
| Reset ranking only | Settings → Clear learned data |
| Reset clipboard only | Delete `clipboard-history/` and `vault/` while Ansa is closed |
| Full reset | Close Ansa, delete `%LOCALAPPDATA%\Ansa\alpha` |
| Move to a new machine | Copy the directory; secrets sealed with DPAPI will not decrypt on another machine or user |

A verified backup/restore path exists in the storage layer and is exercised by
`ansa storage --demo`; there is no desktop backup screen yet.
