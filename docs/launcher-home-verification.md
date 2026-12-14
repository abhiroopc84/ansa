# Launcher Home Verification Record

Date: 2026-12-08. Workspace: `kind-panda`, based on the platform-parity branch
(`01e9b60`) so the redesign reuses the existing scripts, window-management,
clipboard and X11 workspace implementations.

## Final results

| Check | Result |
| --- | --- |
| Windows `cargo fmt --all -- --check` | Passed |
| Windows `cargo check --workspace --locked` | Passed |
| Windows `cargo test --workspace --locked` | Passed |
| Windows `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Windows `cargo build --locked -p ansa-desktop` | Passed |
| Windows `ansa-desktop --interaction-smoke-test` | 102 stages passed. Native HWND `expanded [4410, 1320, 624, 552]`, `compact [4410, 1320, 624, 64]` in the final run; an earlier DPI-aware run read `975×690` / `975×80` at 125% scaling. In both runs x/y/width stayed fixed and the test asserted the GPUI viewport followed each native height. |
| Linux (WSL) `cargo fmt --all -- --check` | Passed |
| Linux `cargo clippy --workspace --all-targets --locked -- -D warnings` | Passed |
| Linux `cargo test --workspace --locked` | Passed |
| Linux `cargo build --locked -p ansa-desktop` | Passed |
| X11 home fixture (`scripts/linux/test-x11-home.sh`) | Passed: 780×552 expanded, 780×64 search-only, 780×108 strip, real focus/first-character retention, Favorites/order/restart, Clipboard History, Window Management, compact↔expanded transitions. |
| X11 retained-launcher fixture (`scripts/linux/test-x11-launcher.sh`) | Passed: summon/toggle, nested Escape, focus restore, Left Half placement, workspace move/switch, contextual picker, Previous Workspace, WM close. |

The fixture only passes `anchored` after the settled X11 position is observed.
Openbox may briefly place a remapped iconified window before the anchor request
is applied; the settled anchor and every in-session expand/collapse have the
same top-left/width. This residual remap animation is documented as a platform
limitation rather than hidden by the test.

## Native resize fixes discovered by the tests

1. **Windows viewport did not follow the native frameless resize.** The pinned
   GPUI 0.2.2 backend updates its logical viewport and renderer only from
   `WM_SIZE`. A frameless `SetWindowPos` could leave that unobserved, so compact
   content (the Favorites strip) was clipped above a transparent gap. The native
   resize now posts the matching `WM_SIZE` and pumps a few frames; the smoke test
   asserts the GPUI viewport matches each native height.
2. **Windows non-client insets** made GPUI's own resize grow the 780 px panel.
   Height-only `SetWindowPos(SWP_NOMOVE)` plus an immediate rounded-region and
   backdrop resize avoids that.
3. **X11 reparenting WMs re-place remapped clients.** The anchor is reasserted
   after observed activation and on the next frames, and every in-session resize
   reuses the same work-area anchor. Wayland is never bypassed.
4. **Escape from a root-level window overlay** now returns to empty Root Search,
   matching the reset-to-root lifecycle; the retained-launcher fixture was updated
   for that specified behaviour.

## Screenshots

Linux (Xvfb + Openbox, root-cropped to the real client bounds):

- `linux/01-before.png`
- `linux/02-expanded-home.png`
- `linux/03-compact-search-only.png`
- `linux/04-compact-favorites.png`
- `linux/05-expanded-search.png`
- `linux/06-first-use-home.png`
- `linux/07-personalized-home.png`
- `linux/08-favorite-actions.png`
- `linux/09-active-run.png`
- `linux/10-window-mode-settings.png`
- `linux/11-clipboard-from-compact.png`
- `linux/12-window-management-from-compact.png`

Windows (native screen capture with DPI-aware HWND readback):

- `windows/01-before.png`
- `windows/02-expanded-home.png` (780×552 logical / 975×690 physical)
- `windows/03-compact-search-only.png` (780×64 logical / 975×80 physical)
- `windows/04-compact-favorites.png` (780×108 logical / 975×135 physical)
- `windows/07-personalized-home.png`

Windows expanded-search, Action Panel, active-run, Settings, Clipboard and
Window Management captures were not taken; the Linux fixture covers those
states. No screenshot is fabricated.

## Correction pass (second iteration)

A follow-up review found the anchoring fixture green but the interaction
polish, the classic-application artwork and the mixed-provider ordering still
wrong. This section records only what this pass measured.

### Root cause of the remaining presentation defect

The native anchoring was already correct in this worktree: `place_launcher`
centres on the *expanded* frame height once per summon and
`resize_launcher_height` then only changes height with `SWP_NOMOVE`. What was
still wrong was everything layered on top of it:

1. `home.manual` could hold a stale `Some(true)` for a launcher whose query had
   been cleared by a path that did not go through `on_input_changed`.
2. The expansion control was a text button with a separate `↓` keycap and a
   floating tooltip whose caption was captured at build time; switching states
   left the previous `Show Home` tooltip painted under the new
   `Collapse Home` one.
3. In the 64 px frame that tooltip cannot fit, so GPUI clamped it into the
   rounded corners and its text pixels stayed in the clipped corner area — this
   is the origin of the "bright pixels near the right corners" in the report.
   ANSA's own captures show zero bright pixels in a 24 x 14 window at each
   corner; the specks appear only while a tooltip is active.

### Native geometry measured this pass

`ansa-desktop.exe --interaction-smoke-test` drives the real HWND through
compact -> type -> expanded -> clear -> compact -> Down Arrow -> expanded Home
-> manual collapse -> compact -> Action Panel -> compact and asserts the anchor
on every stage:

```text
Ansa native HWND geometry: expanded [1432, 705, 975, 690], anchor stable across
  compact/expanded/manual-home/action-panel stages
```

`scripts/capture-after-windows.ps1` captures the same states on the live desktop
with `GetWindowRect` readback and posted input, and writes
`outputs/launcher-home/windows/after-geometry.txt`:

```text
GEOMETRY after-01-compact-search-only.png  x=1432 y=705 w=975 h=80
GEOMETRY after-02-typed-expanded.png       x=1432 y=705 w=975 h=690
GEOMETRY after-03-cleared-compact.png      x=1432 y=705 w=975 h=80
GEOMETRY after-04-manual-home.png          x=1432 y=705 w=975 h=690
GEOMETRY after-06-search-character.png     x=1432 y=705 w=975 h=690
```

X, Y and width are identical in every state; only height changes, and clearing
the query and collapsing Home both return the exact original 80 device px
(64 logical px at 125 % scaling).

Captures: `after-01` compact search-only, `after-02` typed search, `after-03`
cleared back to compact, `after-04` manually expanded Home, `after-06` search
for `char` showing the Character Map row with its real icon.
`scripts/capture-home-populated.ps1` seeds Favorites and usage history while
the launcher is stopped and captures `after-07-populated-home.png`
(`x=1432 y=705 975x690`): Favorites (Settings, About Ansa) precede Commands,
no row repeats a category label, and no item is duplicated. Suggestions are
absent because both used identities are already favorites, which the model
excludes on purpose.

### Application artwork

Diagnosis, in order:

1. `ansa apps` shows Calculator / Camera / C-Media as
   `shell:AppsFolder\<AUMID>` (packaged, no icon source) and Character Map as a
   classic shortcut whose `IconLocation` is `%windir%\system32\charmap.exe,0`.
2. `ExtractIconExW` finds two icons in `charmap.exe`, so extraction itself is
   possible; the literal `%windir%` string never reached it.
3. After expanding the location, the cached ICO still rendered as an opaque
   square: `GetDIBits` on a classic icon returns no usable alpha, and the AND
   mask was carried into the file but never applied to the pixels.

Fixes: `start_menu::usable_icon_location` (environment expansion, quote
stripping, absolute-path check, target fallback) and
`icons::apply_mask_transparency` (mask-driven alpha). Verified by
`start_menu::tests::shell_icon_locations_are_expanded_and_never_literal` and
`icons::transparency_tests::extracted_classic_icons_keep_their_mask_transparency`,
and visually in `after-06`.

Packaged applications were still generic at the end of this pass; the third pass
below resolves them.

## Third pass: content-aware Home, grouping, packaged artwork

Follow-up work on the three items left open above.

### Home sizing

`Launcher::launcher_height` replaced `presentation().height()` on both the
placement and resize paths. Zero-query Home is
`HEADER_HEIGHT + FOOTER_HEIGHT + 2 × LIST_INSET + slots × results_row_height`,
clamped to `HOME_MIN_HEIGHT .. EXPANDED_HEIGHT`, where `slots` is the exact
layout the list renders. Typed search, command views, editors and the Action
Panel keep the 552 px class so the frame cannot jump while typing.

Live desktop measurement (same anchor, same width):

```text
after-01 compact           x=1432 y=705 w=975 h=80
after-02 typed search      x=1432 y=705 w=975 h=690
after-03 cleared           x=1432 y=705 w=975 h=80
after-04 manual Home       x=1432 y=705 w=975 h=500   <- was 690
after-08 broad search "c"  x=1432 y=705 w=975 h=690
after-09 search "calc"     x=1432 y=705 w=975 h=690
```

A fresh six-command Home is 400 logical px (7 slots), so the previous ~150 px of
unused space is gone while the search bar keeps its position.

### Section layout

`result_groups` partitions the ranked list instead of reordering it, activates at
eight rows with at least two kinds, promotes an exact title or alias into
`Best Match`, and never emits an empty heading. Headings are visual slots only,
so selection and scroll-into-view keep working. `after-08-search-broad.png` shows
`Commands` then `Applications`; `after-09` shows a four-row flat list (below the
grouping threshold) with `Calculator` first.

### Packaged artwork

`packaged.rs` now publishes the AppsFolder parsing name as the icon source;
`icons.rs` routes that prefix through `SHCreateItemFromParsingName` +
`IShellItemImageFactory::GetImage` at 64 px, reusing the DIB reader and ICO
assembler. Measured on this machine:

```text
Calculator (packaged)   64x64, opaque body 3116 px, transparent 1088 px
Camera (packaged)       64x64, opaque body 2916 px, transparent 1156 px
C-Media (packaged)      64x64, opaque body 2287 px, transparent 1764 px
```

`icons::packaged_tests::packaged_applications_resolve_shell_artwork` asserts the
same invariants (square edge within the cap, opaque body, transparent
background, identity preserved in the cache entry) and names the machine as
untested when none of the sample identities is installed.

`after-08-top.png` and the zoomed `after-09-icon.png` show the C-Media and
Calculator logos rendering in the launcher itself.

### Automated results this pass

| Check | Result |
| --- | --- |
| Windows `cargo fmt --all -- --check` | Passed |
| Windows `cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| Windows `cargo test --workspace` | Passed, 0 failures (platform-windows 147 + 2 ignored, ui-gpui 67, alpha suite green) |
| Windows `ansa-desktop --interaction-smoke-test` | Passed, 102 stages, 7 native geometry stages |
| Windows live-desktop geometry fixture | Passed, coordinates above |
| Linux (WSL) `cargo fmt --all -- --check` | Passed |
| Linux (WSL) `cargo clippy --workspace --all-targets -- -D warnings` | Passed |
| Linux (WSL) `cargo test --workspace` | Passed, every suite `ok`, 0 failures |
| Linux (WSL) `cargo build -p ansa-desktop` | Passed |
| Xvfb + Openbox `scripts/linux/test-x11-home.sh` | Passed: `expanded 250 124 780 552`, `compact 250 124 780 64`, `compact-favorites 250 124 780 108`; identical X/Y/width across all eleven states, native focus, first-character retention, Favorites order, settings and view navigation |

The Linux run used the WSL toolchain with `CARGO_TARGET_DIR=$HOME/ansa-linux-target`
and LF copies of `scripts/linux/*.sh` (the Windows checkout stores them with
CRLF, which bash rejects). The tracked scripts were restored afterwards; the
fixture itself is unchanged.

## Fourth pass: section rhythm, `>>` mark, settings page

Three follow-ups from using the launcher.

### Gap above the first section

`Launcher::list_top_inset` returns 0 when the first slot is a heading, heading
slots are centred, and the content-aware height uses the same value. The
`Commands` label now sits ~20 device px under the header separator instead of
~38, and the frame shrinks by the same 8 logical px:

```text
Windows  after-04 manual Home   x=1432 y=705 w=975 h=490   (was 500, then 690)
X11      02-expanded-home       250 124 780 392            (was 400)
```

### ANSA mark

`>>` in Micro 5 (bundled at `assets/fonts/Micro5-Regular.ttf`, OFL 1.1,
registered with the Geist faces) via `visual::logo_mark`. `ansa.svg` and
`Icon::Ansa` are gone; the footer crop shows the pixel glyph aligned with the
`Home` label.

### Settings page

Two columns, grouped rows, no essay. The long capability text moved to the About
command and `PersistedSettings::summary` was deleted with it; the
`COMMAND DETAILS` strip is skipped for this page. Everything — Home,
Maintenance, Behavior, Integration — is visible at 552 logical px without
scrolling:

```text
Home                        Maintenance
  Favorites strip   Off       Clear learned rankings            Clear
  Favorites section On        Remove unavailable favorites      Remove
  Suggestions       On
  Commands          On      Behavior
  Active runs       On        Expand on Down Arrow              On
                              Learn from usage                  On
                              Reset to root search              Immediate
                            Integration
                              Applications  174 · 3 broken
                              Summon        Ctrl+Space
                              Appearance    Solid · Dark
                              Vault         WindowsDpapi · Ready
                              Storage       Open · schema v3
```

### Selection after grouping

A query change selects the first *visible* row, not rank 0, because grouping can
place a lower-ranked row at the top. This was caught by the capture fixture:
before the fix, `set` selected the Settings *application* while the builtin
`Settings` command was drawn above it, so Enter launched the app instead of
opening this page.

### Automated results

| Check | Result |
| --- | --- |
| Windows fmt / clippy `-D warnings` / `cargo test --workspace` | pass |
| Windows `--interaction-smoke-test` | pass, 102 stages |
| Linux fmt / clippy / `cargo test --workspace` | pass |
| Linux `cargo build -p ansa-desktop` | pass |
| Xvfb + Openbox `test-x11-home.sh` | pass — `expanded-home 250 124 780 392`, `compact 250 124 780 64`, `favorites 250 124 780 108`, settings + search `552`, anchor unchanged |

Captures: `after-04-manual-home.png` (tighter Home), `after-10-settings.png`
(two-column settings), `after-04-logo.png` (the `>>` mark).

## Remaining limitations

- macOS and native Wayland were not physically executed here; Wayland placement
  remains compositor-controlled. The Xvfb fixture is not physical Linux
  acceptance.
- Openbox's map-time placement can move a remapped window for a frame before the
  X11 anchor reassertion settles.
- Recent Files and persisted search history do not exist in ANSA, so no section
  or reset control is fabricated for them.
- ANSA's script runner permits one active run, so Active Runs shows one entry.
- Arbitrary built-in/snippet/script global hotkeys are not implemented; apps and
  quicklinks support them, and aliases/window hotkeys use their existing paths.
- The WSLg repeated first-frame stall remains the separate pre-existing issue.

## Fifth pass: glass mode, overlay sizing, heading bands

### Native geometry (Windows, 125 %, anchor x=1432 y=705 w=975)

`scripts/capture-glass-windows.ps1` runs the launcher without `--opaque`, seeds a
throw-away profile per run and reads the rectangle back with `GetWindowRect`.

| Capture | Native rect | What it proves |
| --- | --- | --- |
| `glass-01-home.png` | 975 × 490 | content-sized Home in glass |
| `glass-02-actions-panel.png` | 975 × 490 | **panel open, frame unchanged** |
| `glass-03-search.png` | 975 × 690 | `c`, 50 results |
| `glass-04-search-bright-desktop.png` | 975 × 690 | same frame over a full-screen white window |
| `glass-light-01…04` | identical | light palette uses the same rectangles |

`glass-02` is the regression evidence for the reported "opening actions expands
the window": the rectangle is byte-identical to `glass-01`. Before the change the
same action moved the frame to 690, the standard expanded class.

### Hairline contrast (0–255 luma, one device px at the header boundary)

| Backdrop | Theme | Panel | Separator | Scrollbar thumb / track |
| --- | --- | --- | --- | --- |
| dark app | dark | 29.7 | **82.0** | 78 / 45 |
| white app | dark | 47.7 | **82.0** | 78 / 46 |
| dark app | light | 253.9 | **171.0** | 175 / 254 |
| white app | light | 255.0 | **171.0** | 175 / 255 |

The separator's absolute value is independent of the backdrop in both themes,
which is the property the fixed-grey tokens could not have: they were compared
against the desktop showing through the tint. The scrollbar thumb sits ~4 device
px inside the content edge (inset 2 logical px), does not overlap text, and reads
at Δ33 (dark) / Δ79 (light) against the panel.

`screenshot glass-corners-before-after.png` puts the reported corner artifact
(4× zoom of the supplied screenshot) beside the same tile at 4× in the current
build: the dotted ring came from a 1 px border on a small radius rasterising as
1.25 device px, and glass mode now defines the tile by its fill alone.

### Heading bands

`Search Results` ink starts 23 device px below the header rule (18 logical) and
every heading now occupies one `row_height` band, so the strip is no longer a
28 px label squeezed under the rule. In the capture the count text ends 25 device
px from the right edge, matching the list inset plus heading padding.

### Automated results

| Check | Result |
| --- | --- |
| `cargo test -p ansa-ui-gpui` | 74 passed (adds `the_action_panel_only_widens_home_as_far_as_the_overlay_needs`) |
| `cargo test -p ansa-ui-components` | 28 passed (glass tint contract at 0.90, text/caret contrast over black and white backdrops) |
| `cargo clippy --workspace --all-targets -D warnings` (Windows) | clean |
| `--interaction-smoke-test` | 102 stages, including the new panel assertion (`HOME_MIN_HEIGHT ≤ h ≤ EXPANDED_HEIGHT` and `h ≥ panel_height_hint()`) |
| Linux: `cargo fmt --check`, clippy `--all-targets -D warnings`, `cargo test --workspace`, desktop build | pass |
| Xvfb + Openbox `test-x11-home.sh` | PASS — `expanded-home 250 124 780 392`, `compact 780 64`, `favorites 780 108`, `search/settings 780 552`, anchor held; the new Home + Action Panel step (`height_same`) passes |
