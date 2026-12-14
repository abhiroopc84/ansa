# Launcher Home, Favorites, Suggestions and Window Modes

This documents the root launcher redesign. The launcher still runs on Rust and
GPUI; no webview, Tauri, Electron or Svelte code was added. Asyar and Raycast
were used for behaviour only (zero-query structure, run tracking, anchor-stable
resizing, compact mode). Their branding, assets and implementation were not
copied.

## 1. Root presentation state machine

`crates/ui-gpui/src/home.rs` owns the zero-query model. Presentation is derived,
not stored as scatter of independent size flags:

```text
WindowModePreference  Compact | Expanded        (persisted)
Query                 empty | non-empty         (engine)
Child view            root | feature/detail/form/editor
Overlay               none | Action Panel/alias editor
Manual override       None | Some(expanded)
Strip available       compact_favorites && favorites non-empty
        │
        ▼
RootPresentation      SearchOnly | FavoritesStrip | Expanded
Native height         64 | 108 | 552 logical px
```

Rules:

| Preference | Query | Child view | Overlay | Result |
| --- | --- | --- | --- | --- |
| Compact | empty | root | none | SearchOnly (or FavoritesStrip) |
| Compact | non-empty | root | none | Expanded |
| Compact | any | command/editor | any | Expanded |
| Compact | any | root | Action Panel | Expanded |
| Expanded | any | any | any | Expanded |
| any | any | any | manual collapse | SearchOnly |

`Launcher::presentation` is recomputed every frame; `Launcher::sync_launcher_size`
resizes only when the effective height (or scale factor) changes. Temporary
`manual` expansion/collapse never writes the preference. Search, Action Panel,
command views, editors, placeholders and the Windows window editor all force
`Expanded`, so typing and Down Arrow never require a separate expand command.

Presentation and staging are pure enough to unit test:
`home::tests::presentation_is_derived_from_the_current_interaction`.

## 2. Empty-query home model

An empty query is `home_results()`, not "no results" and not a ranked catalog:

- **Active Runs** — the single running script the existing runner allows, with a
  `launcher-run:<run-id>` identity so it cannot become a favorite.
- **Favorites** — stable IDs in the user's stored order. Missing, disabled,
  uninstalled or platform-unsupported entries are omitted; no substitute is run.
- **Suggestions** — bounded local frequency plus two-week recency decay
  (`sqrt(count) * freshness`), resolved through the same catalog, never raw
  clipboard entries. Ties sort by score then stable ID.
- **Commands** — curated first-use commands, resolved against the live provider
  snapshots for the current platform. Only registered commands appear.

Sections with no items are not added, so no empty headings render. Home rows are
clones of the catalog commands with `subtitle = None` (privacy: no snippet body,
clipboard text, path or script output). Limits: suggestions 5, commands 6;
Favorites are user-controlled and the list scrolls inside a fixed window.

The model is cached by `(provider catalog revision, recency hour, run ID)` and
invalidated on catalog rebuilds, favorites/usage writes, alias changes, script
start/finish and preference changes. Opening the launcher does not re-scan
clipboard history, rank the whole catalog, decode icons or migrate storage.
Usage is capped at 512 command identities and 100 per command.

## 3. Favorites and usage persistence

Stored through the existing revisioned `settings` table:

- `launcher_preferences` → `LauncherPreferences`
- `launcher_history` → `LauncherHistory`

`LauncherHistory` contains:

```text
favorites: Vec<CommandId string>        exact user order
usage:     BTreeMap<CommandId, {count, last_used_hour}>
aliases:   BTreeMap<CommandId, alias>
hotkeys:   BTreeMap<CommandId, chord>   application/quicklink bindings
migrated_window_favorites: bool
```

Identities are `namespace:local` (`app:`, `builtin:`, `quicklink:`, `snippet:`,
`script:`, `window:`), never display names. Writes use compare-and-swap on the
stored revision. Unknown/corrupt values fall back to safe defaults with the
existing diagnostics. Favoriteable kinds exclude raw clipboard entries, live
window rows (`SearchRole::OpenWindow`), setup and other ephemeral results.

Usage is recorded only after a successful observed launch, feature open, snippet
insertion, script start or applied window command. Rendering, hover, keyboard
selection, provider matches and failed/cancelled operations do not add usage.
Private/local controls: Settings → Launcher → *Learn from launcher usage*,
*Clear Launcher Usage and Learned Rankings*, and per-item *Reset Ranking*.
Nothing is transmitted.

Windows window-management favorites that were previously stored in the window
settings blob are migrated once into the shared favorites list (deduplicated,
`migrated_window_favorites = true`).

## 4. Action Panel and footer

The existing `ActionPanel` is reused for home, search results and compact
favorites. New actions are appended only for supported item kinds:

- Add to/Remove from Favorites
- Move Favorite Up/Down (only when an available favorite neighbor exists)
- Assign Alias (built-in, application, quicklink, snippet, script)
- Assign Hotkey (applications and quicklinks on Windows/X11/macOS)
- Reset Ranking (when usage exists)
- Edit Script (script commands)
- Cancel Script / View Output (active run rows)
- Window-specific Configure/Duplicate/Settings actions that already existed

Window commands keep their existing hotkey/alias editor. Unsupported actions are
not shown rather than no-ops. The footer keeps the existing contextual primary
label (`Open Application`, `Open Clipboard History`, `Insert Snippet`,
`Run Script`, `Apply Layout`, …), Enter/Actions keycaps and hides entirely in
compact search-only mode. Transient notices use the existing notification strip.

## 5. Compact mode and compact Favorites

`Show Favorites in Compact Mode` draws a fixed 44 px strip beneath the search
header. It is a projection of the same favorites list and order; icons use
`result_artwork` (native application artwork and semantic command glyphs),
have tooltips/accessible labels on the accessibility candidate, and support
mouse activation. Tab/Shift+Tab cycles icons plus a `+N More` overflow control;
Enter activates the focused icon or opens the full home list. Down Arrow in the
search field expands home and selects the first row. `Ctrl+Shift+H` toggles
temporary collapse/expansion. Capacity is width-aware and capped at 8 icons.

When the user has no favorites, the strip is not allocated and the launcher is
only the search header (64 logical px).

## 6. Native geometry

Tokens live in `home.rs`: width 780, header 62, footer 42, search-only 64,
with-strip 108, expanded 552. Values are logical pixels and converted by each
backend.

The search header anchor is computed once per summon from the pointer monitor's
work area: the expanded frame is centered and the same top edge is reused for
compact/strip heights.

- **Windows** (`platform-windows/src/visibility.rs`): `place_launcher` computes
  the anchor on the cursor monitor with `GetMonitorInfoW` and per-monitor DPI,
  then `resize_launcher_height` changes only height with `SWP_NOMOVE`. This
  avoids GPUI's cached non-client insets on the frameless popup. Verified native
  geometry in the interaction fixture: x/y/width unchanged, height 690→80→690
  device px at 125% scaling.
- **X11** (`platform-api/src/window/x11_native.rs`): `_NET_MOVERESIZE_WINDOW`
  with StaticGravity carries the client origin and target height; the anchor is
  re-asserted on the two frames after activation because reparenting WMs
  (Openbox) re-place a remapped client. Wayland is never bypassed.
- **macOS**: AppKit frame positioning keeps the expanded top edge and
  `setFrame_display` resizes downward in points. This path is implemented but
  was not executed in this environment.
- **Wayland**: only the top-level height is requested through GPUI; the
  compositor owns placement. Horizontal/vertical anchor stability therefore
  depends on the compositor and is documented as a limitation, not bypassed.

Resizes are applied after the view update via `Window::defer`, with a
superseded-request guard, so a stale height cannot win and content/layout and
native bounds change in the same frame. There is no animation and no sleep- or
timer-based focus/resize synchronization. Focus is restored after the new
surface is rendered (`restore_launcher_focus` defers to the newly mounted form,
editor, feature search or root input). The search `TextInput` entity is never
recreated, so caret, selection, IME composition and the first keystroke survive
transitions.

## 7. Visibility and reset

Existing Windows hide/show, X11 minimize/remap, macOS retained panel and
Wayland fallback lifecycles are preserved. Logical visibility is still separate
from native existence. Hiding calls `on_launcher_hidden`; summoning calls
`on_launcher_summon`.

`Reset to Root Search`: Immediate (default), 15/30/60 seconds, or Remember
current view. Delayed resets are evaluated at the next summon, so reopening
inside the window restores the previous valid state. Reset returns to root,
clears the query and selection, closes overlays/aliases/detail, and recomputes
the default presentation. It does not run when an editor is open, a file picker
or discard confirmation is active, or IME composition is in progress; background
scripts continue.

## 8. Active runs

Existing runner state drives `Active Runs`; no second run registry exists.
While a script runs, the home row shows its script name, terminal semantic icon,
`Running` subtitle and a pulsing-free active state; the Action Panel offers
View Output (focuses the existing Scripts view) and Cancel Script. Dismissing or
reopening the launcher keeps the run because scripts are polled independent of
view lifetime. On completion the existing Scripts console retains output and a
concise transient notice reports finished/cancelled/failed without putting old
output on home.

## 9. Settings

The existing Settings command now renders a Launcher Window section with
Compact/Expanded visual previews and these controls, persisted immediately:

- Show Favorites in Compact Mode
- Expand on Down Arrow
- Show Favorites / Suggestions / Built-in Commands / Active Runs on Home
- Learn from launcher usage (local)
- Reset to Root Search timing
- Clear Launcher Usage and Learned Rankings
- Remove Unavailable Favorites

## 10. Testing and limitations

Automated:

- `cargo test --workspace` covers storage round-trip/order, home assembly,
  section omission, selection index mapping, suggestion ranking/decay/tie
  determinism, identity-based favorite resolution, privacy stripping,
  presentation derivation, reset timing.
- Windows `--interaction-smoke-test` exercises native HWND geometry across
  Compact→Expanded→Compact, first-character retention and focus, Action Panel
  expansion, and the existing 102-stage journey.
- `scripts/linux/test-x11-home.sh` uses XTest, an independent X11 connection for
  bounds, opens Settings with a real mouse click, persists Compact and Favorites,
  restarts the app, exercises clipboard/window views and a live script run.

Verification status, exact native runs and the final harness blocker are recorded
in [`launcher-home-verification.md`](launcher-home-verification.md).

Known limitations:
- Recent Files and search-history persistence do not exist in ANSA; no empty
  section or fake data is shown.
- ANSA's runner permits one active script; Active Runs therefore displays one
  entry rather than three.
- Arbitrary built-in/snippet/script global hotkeys are not implemented. Alias
  assignment works for them; the existing window-command hotkey editor is kept.
- **Packaged Windows applications resolve their own artwork.** Packaged
  identities (`shell:AppsFolder\<AUMID>`) have no file for `ExtractIconExW`, so
  `icons::build_packaged_ico` requests the item's 64 px logo through
  `SHCreateItemFromParsingName` + `IShellItemImageFactory::GetImage` and writes
  it through the same ICO cache. A generic glyph remains only when the shell
  returns no image for that identity.
- Search results are grouped into `Best Match` / `Commands` / `Applications` /
  `Window Management` / `Snippets` / `Scripts` / `Clipboard` once the ranked list
  reaches eight rows and mixes at least two kinds; narrower or single-kind
  result sets stay a flat ranked list.
- Expanded Home is content-sized: header + footer + one row per slot, clamped
  between `HOME_MIN_HEIGHT` and `EXPANDED_HEIGHT`. Typed search, command views,
  editors and the Action Panel keep the stable 552 logical px class.
- macOS and Wayland builds were not physically executed here. Wayland placement
  remains compositor-controlled.
- On X11, a reparenting window manager may place a remapped iconified launcher
  for a frame before the anchor reassertion settles; every in-session expansion
  and collapse keeps the search header fixed.
- The pre-existing WSLg repeated first-frame stall and Xvfb/nested-compositor
  limits still apply; Xvfb results are not physical Linux acceptance.

## 11. Correction pass: header, rows, ranking, artwork

This pass kept the presentation architecture above and corrected the defects it
did not cover.

### Header and expansion control

- `Show Home` / `Collapse Home` is an icon-only control (`chevron-down` /
  `chevron-up`) inside a 28 x 28 hit target; the accessible name stays
  `Show Home` / `Collapse Home` and now changes with the effective action.
- The floating tooltip is attached only when the frame is Expanded. In the
  64 px frame the popup is taller than the window, so GPUI clamped it into the
  rounded corners and left fragments of the previous label visible there; the
  accessible name and Down Arrow carry the same information compactly.
- The header separator is one hairline in both focus states. Keyboard focus is
  shown by the caret and the accented search glyph instead of a full-width
  accent underline, so the header no longer changes colour when it gains focus.
- The search glyph, input and trailing control share the same 62 px header row,
  so the text baseline and left padding are identical in both presentations.

### Result rows

- `row_description` drops the provider description on application and quicklink
  rows (`Packaged application · Windows`), which restated the row's own kind.
  Window-management, clipboard, snippet and script rows keep theirs.
- Rows with metadata are 46 logical px (`ROW_HEIGHT_METADATA`); single-line home
  rows stay 40. Title 14/18, metadata 11/14 with one 1 px gap, text block
  vertically centred against the 30 px artwork.
- Selection is a 16 % accent wash on the selected row; hover is applied only to
  unselected rows, so the two states can no longer fight over one background.
  Native artwork is never recoloured by selection.
- The trailing category column only exists when the list actually mixes kinds
  (`results_have_mixed_categories`). A Home `Commands` section, or a
  single-category result set, no longer repeats `Command` on every row, and the
  title is given the reclaimed width.
- The result count is reported as `50+` when the provider limit truncated it.
- `ScrollThumb` is 4 px wide with a 2 px inset inside the list's own padding.

### Footer

- The decorative arrow before the primary action label is gone (it duplicated
  the label and the Enter keycap).
- Appearance utilities moved next to the identity and context on the left, so the
  right side is only `primary action + Enter` and `Actions + Ctrl K`.
- The footer still does not render in the compact search-only frame.

### Search ordering

`FeatureRegistry::search_with` merged providers with
`(tier, quality, favorite, recency, usage)` and no further tie-break, so results
inside one tier kept provider emission order: every built-in command was listed
before every application that matched equally well. The merged key now ends with
the normalized title and the stable command id, which makes ordering
deterministic and lets an equally strong application compete on the same tier.
Punctuation handling is unchanged and deliberate: `;`, `:`, `,`, `-`, `_`, `.`,
`/` and `\` normalize to a space, so `c;` is the query `c` and is documented by
`ansa_search::normalize`.

### Native application artwork

Two independent defects produced the generic application glyphs:

1. **Discovery.** Packaged applications (`shell:AppsFolder\<AUMID>`) have no
   `icon_source` at all, and classic shortcuts often store
   `%windir%\system32\charmap.exe,0` or `,0`. The extractor requires an absolute
   existing file, so both were unusable. `start_menu::usable_icon_location`
   expands `%NAME%` references, strips quotes, rejects unknown variables and
   relative paths, and falls back to the shortcut target when the location has
   no path.
2. **Extraction.** Classic icons keep transparency in the monochrome AND mask
   and leave the 32-bit alpha channel empty or fully opaque. The cached ICO was
   therefore decoded as an opaque square. `icons::apply_mask_transparency`
   rebuilds alpha from the mask, so the icon shape composites over the row.

Packaged application artwork is still unresolved (see limitations).

## 12. Content-aware Home, section layout, packaged artwork

### Home sizing

`Launcher::launcher_height` is now the single height authority for both
`place_windows_launcher` and every resize path. Zero-query Home computes
`HEADER_HEIGHT + FOOTER_HEIGHT + 2 × LIST_INSET + slots × row_height` and clamps
it to `HOME_MIN_HEIGHT .. EXPANDED_HEIGHT`; `slots` is the same layout the list
renders, so the frame always matches the content. Typed search, command views,
editors and the Action Panel keep the fixed 552 px class, which is what stops the
footer from jumping while typing or while a result batch arrives. Measured on the
live desktop: a fresh six-command Home occupies 500 device px (400 logical)
instead of 690.

### Section layout

`result_groups::slots` partitions the ranked list; it never reorders it. Ranking
still runs globally first, then each row is assigned to one section, so a strong
application cannot be pushed below weaker commands in the same tier. `Best Match`
is emitted only for an exact title or alias match. Grouping activates at eight
rows with at least two kinds; otherwise the list stays flat. Selection remains an
index into `engine.results()`, and headings are pure visual slots, so keyboard
navigation and "scroll selection into view" keep working across boundaries
(`results_slot` maps row → slot through the same layout).

### Packaged application artwork

`AppEntry.icon_source` for a packaged identity is now the AppsFolder parsing name
itself. `extract_icon_to_ico` routes that prefix to `build_packaged_ico`, which
initialises COM on the worker thread, creates the shell item, requests a 64 px
icon, converts the HBITMAP through the existing DIB reader, rebuilds alpha from
the synthesized mask and writes the same single-image ICO. Verified against the installed Calculator, Camera and C-Media identities (64 × 64,
opaque body, transparent corners) and visually in the launcher.

## 13. Typography, section rhythm, settings page

### The ANSA mark is now type

`>>` is rendered in **Micro 5** (`assets/fonts/Micro5-Regular.ttf`, SIL OFL 1.1,
registered alongside Geist) through `visual::logo_mark`, and replaces the
`ansa.svg` glyph in the footer. The SVG asset and the `Icon::Ansa` variant were
removed, so there is exactly one representation of the mark.

### Section rhythm

A leading section heading no longer carries a full row's worth of empty space:
heading slots are centred and the list drops its top inset when the first slot is
a heading (`Launcher::list_top_inset`). The content-aware height uses the same
value, so the window shrinks with the gap instead of leaving it empty. Measured
gap between the header separator and the `Commands` label: ~20 device px at
125 %, previously ~38.

### Settings page

Rebuilt as a two-column preferences page: a title and one-line subtitle, two
mode cards with window sketches, then `Home` / `Maintenance` on the left and
`Behavior` / `Integration` on the right. Every group fits without scrolling at
the standard expanded height. The `Integration` group shows one short value per
line (applications, summon, appearance, vault, storage) instead of the previous
multi-paragraph capability essay; that text now lives in the About command, where
it belongs. The `COMMAND DETAILS` strip is suppressed for the settings page, and
`PersistedSettings::summary` (only used by the essay) was removed.

### Selection follows the visible order

With grouped results the top-ranked row can live in a later section, so a query
change now selects the first *visible* row (`Launcher::first_result_row`) instead
of rank 0. Enter therefore always acts on the row at the top of the list, which is
what the highlight shows.

## 14. Glass mode: derived hairlines and overlay sizing

### Why fixed greys fail in glass

The panel tint is translucent (`Theme::glass_tint`), so every hairline drawn in a
fixed grey was really being compared against *the desktop behind the window*, not
against the panel. Over a dark application a `#393939` separator is invisible;
over a bright one the same line blends the other way. The tint is now 0.90
(previously 0.84), which keeps the backdrop visible while holding the panel tone
close to the opaque theme.

`Palette::for_window(light, glass)` then derives everything that draws a hairline
from the theme's own text colour:

| Token | Opaque | Glass |
| --- | --- | --- |
| `line` (separators) | `theme.border` | `text @ 0.28` |
| `theme.border` (panel, keycaps, tiles) | `#3a3a3a` / `#d4d4d4` | `text @ 0.24` |
| `scrollbar` | `text @ 0.22` | `text @ 0.26` |
| `hover` | `#353535` / `#e8e8e8` | `text @ 0.09` |
| `key` | `surface_raised` | `text @ 0.07` |

Because these are painted *on* the panel, their absolute value no longer depends
on what is behind the window: the header separator measures 82.0/255 over both a
dark and a maximally bright (white, full-screen) desktop, and 171.0/255 in the
light theme over the same two backdrops.

### Icon tiles

Icon tiles carried a 1 px border on a small radius. At 125 % that border is
1.25 device px, so its arc renders as a dotted ring; over a translucent panel the
effect was pronounced enough to read as dirty corners. In glass mode the tile is
defined by its fill alone (`visual::tile`), and the hairline is kept only for
opaque windows where it rasterises cleanly.

### The Action Panel is an overlay, not a height class

`panel.is_some()` remains an expansion *reason* (compact → expanded), but it no
longer forces the 552 px class. `Launcher::launcher_height` defers to
`overlay_height(content, overlay)`: the Home content height, widened only as far
as an open panel needs (`108 px` of chrome plus `32 px` per action) and clamped to
`HOME_MIN_HEIGHT .. EXPANDED_HEIGHT`. Opening the panel on a tall Home no longer
moves the window at all, which is what produced the unexplained growth.

### A monotone theme

The palette carries no hue: `Theme::accent` is the theme's own text grey (light on
dark, dark on light), `accent_strong` one step brighter, and `selection` a neutral
wash at 12 %. Result titles, the caret, the search glyph, focus rings, selected
rows and the settings mode cards all derive from those tokens, so the whole
application — not just the icons — is black/grey in dark mode and white/grey in
light mode. `danger` stays chromatic on purpose: an error has to be
distinguishable from emphasis.

### No icon tiles

Command glyphs used to sit in a 30 px rounded tile with a 1 px border. Two
problems compounded: the border rasterises as a dotted ring at fractional scaling,
and the fill (`surface` on a `surface` panel) was only ~6 luma levels apart, so the
box read as a smudge whose corners were the most visible thing about it. The tile
is gone. A command icon is now the glyph alone at 66 % of the row's icon column,
the same optical size as application artwork, which sits bare as well — there is no
rounded shape left in the icon column to mis-render.

### Search results are one list

A query produces one ranked list under a single `Search Results` heading; the
count sits at the right edge of that heading. Section headings (`Commands`,
`Applications`, …) are gone from search entirely: ranking already decides order, so
partitioning only pushed relevant rows apart and repeated the label. Home still
groups (Favorites, Suggestions, Commands, running tasks) because those are
different kinds of content, not different ranks.

### Heading bands

The `Search Results` strip used to render as a bare 28 px label directly under the
header rule while in-list headings occupied a full row. Every heading now sits in
the same `row_height` band, with `section()` at 12.5 px / 20 px line height, and
the strip claims `w_full` so the result count keeps its right-edge position.

## 15. Launcher width across displays

The width is a fixed logical 780 pt everywhere; only the physical pixel count
depends on the display it opens on (780 pt is 975 px at 125 %, 1170 px at 150 %).
That keeps the launcher the same *visual* size relative to text and rows on every
screen, which is what makes Raycast/Spotlight feel identical on a laptop and an
external display. It deliberately does not scale with monitor resolution: on a
wide, low-DPI panel the launcher looks comparatively smaller, but rows and
typography stay legible instead of stretching to the panel.

The size is decided by `place_launcher` from the **cursor monitor** and nothing
else. `GetDpiForWindow` used to be the fallback when `GetDpiForMonitor` failed —
and on a cross-monitor summon that value still describes the monitor the window is
*parked on*, which is how one summon was sized for the laptop and the next for the
monitor. The fallback is now `GetDpiForSystem`, the applied rectangle is read back
after `SetWindowPos`, and a width that does not match `780 pt × dpi/96` is
re-asserted once (logged as `Launcher width: asked … applied … settled …`).

## 16. Frame surface, corners, shadow

The panel is no longer a rounded `Div` clipped by a GDI window region. A window
region clips per pixel, so a 16 pt arc becomes a staircase at 125 %; the region is
gone and the panel is painted as a **vector path** (`visual::panel_surface`,
`PathBuilder::fill` + a 1 px `PathBuilder::stroke` on the same geometry). Measured
across the top-left arc, the old quad produced two intermediate values
(`248 → 126 → 70 → 45`); the path produces three (`248 → 170 → 93 → 57 → 45`), and
the arc advances one pixel per row instead of two or three.

Removing the region also let the compositor own the frame: the window now carries
DWM's own shadow, measured as a gradient outside the panel edge
(`247 → 161` over 14 px above, `238 → 203` to the left) without changing the
window rectangle — `GetWindowRect` still reports `975 × 690`. On Windows 11 the
frame is also asked for rounded corners (`DWMWA_WINDOW_CORNER_PREFERENCE`), which
is a no-op for a composition window on this build and is kept only so the frame and
the painted surface agree on platforms where it does apply.

## 17. Text input: caret and edit menu

The caret is a 2 px quad in `theme.accent` that now blinks: a task toggles it every
530 ms while the field holds focus, and the task is dropped (cancelled) on blur. Any
edit, pointer press or selection resets it to visible so it never blinks through a
keystroke. Verified by capturing the same window 290 ms apart: one frame shows a
30 px bright run at the caret column, the next shows none.

Right-clicking a field opens a native-style **Copy / Cut / Paste / Select All**
menu at the pointer (Copy and Cut dim when there is no selection). It is painted
through `deferred`, so it floats above the list, and it dismisses on an outside
click, on blur, or after an action. Right-clicking inside an existing selection
keeps that selection; right-clicking elsewhere moves the caret first, matching
native inputs.

### Frame border and dismissal (second pass)

Windows 11 draws its own 1 px frame border around every window, at the frame's
corner radius. On a frameless panel that lands a pixel outside the painted arc, so
the corner showed two nested curves. The frame border is now disabled
(`DWMWA_BORDER_COLOR` = `DWMWA_COLOR_NONE`), leaving one hairline: measured across
the left edge, the profile went from `0 → 47 → 74 → 20` (desktop, frame border,
painted border, panel) to `0 → 18 → 74 → 20`.

A launcher belongs to the task the user is in, so it now dismisses whenever the
window loses activation (`observe_window_activation`) instead of only on the global
hotkey. Verified by posting `WM_ACTIVATE(WA_INACTIVE)`: `IsWindowVisible` goes from
`true` to `false`.

### Context menu anchoring and word selection

The edit menu is laid out inside the field, but mouse events arrive in window
coordinates, so it opened offset by the field's own origin. The click is now
translated into the field's space before it is stored: measured on a live window,
a right click at x = 330 device pixels opens the card at x = 330..539.

Double click selects the word under the pointer (triple click selects the field).
Measured on a captured frame: the selected word sits on a `47` luma wash over the
`20` luma panel, with the glyphs still at `244`.
