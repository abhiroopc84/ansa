# Launch assets

## Screenshots cleared for use

Five captures exist and are cleared. They were taken from the running application;
the launcher is a frameless dark glass window. Use these paths exactly, repo-
relative.

| File | What the frame shows | Alt text |
| --- | --- | --- |
| `docs/alpha/screenshots/search/search-mixed.png` | A typed query returning a mixed result list — applications and commands in one ranked list | "Ansa search results for a partial query, mixing applications and commands in one list" |
| `docs/alpha/screenshots/collections/scripts-populated.png` | The scripts collection with entries in it | "Ansa scripts collection with stored entries listed" |
| `docs/alpha/screenshots/collections/snippets-populated.png` | The snippets collection with entries in it | "Ansa snippets collection with stored text entries listed" |
| `docs/alpha/screenshots/window-management/window-actions.png` | The window-actions surface for a selected window | "Ansa window actions: move, resize, focus and close for a selected window" |
| `docs/alpha/screenshots/linux-wsl/04-clipboard-history.png` | Clipboard history with pause/private mode | "Ansa clipboard history list with pause and private mode controls" |
| `docs/alpha/screenshots/setup/setup-welcome.png` (also `setup-shortcut`, `setup-integrations`, `setup-done`) | The five-step first-run check, step 1 | "Ansa first-run setup: step 1 of 5, shortcut and launch status, Continue and Close" |

**Provenance caveat.** The clipboard capture came from a Linux/WSL session. It
shows the clipboard-history surface; it does not show the Windows DPAPI path.
Caption it as the clipboard surface, or re-capture it on Windows before using it in
Windows-facing material.

**Other captures.** More screenshots exist under `docs/alpha/screenshots/`. They
are not cleared for launch use until someone reviews each one against
[../BRAND_GUIDELINES.md](../BRAND_GUIDELINES.md) — some show surfaces that are only
partly wired, and a launch image must not imply more than the build does.

## Logo and icon

These exist in the repository and can be used as-is:

- `assets/branding/ansa-icon.svg` — vector tile, preferred for the web and print
- `assets/branding/ansa-1024.png`, `ansa-512.png`, `ansa-256.png`,
  `ansa-128.png`, `ansa-64.png`, `ansa-32.png` — raster sizes
- `assets/branding/ansa.ico` — Windows icon (7 sizes, 256 → 16)
- `assets/branding/ansa-mark.svg` — transparent mark only, 7:3 (`currentColor`)
- `assets/branding/ansa-mark-dark.png` / `ansa-mark-light.png` — light mark for
  dark surfaces, dark mark for light surfaces
- `assets/branding/ansa-social-1280x640.png` — social / Open Graph card

Rules: no recolouring, no rotation, no glow, no drop shadow, no placing the mark on
a photographic background. The icon on a dark Oxocarbon surface is the default
treatment.

## Capture standard for anything new

1. Capture the real window on Windows 11 x64 at 1x or 2x; never upscale.
2. No mockups, no redrawn UI, no placeholder rows for features that do not exist.
3. Crop to the window edges. The window is frameless — do not draw a title bar,
   border or traffic-light controls onto it.
4. Show real content that the product can actually produce. No invented app names
   that resolve to nothing.
5. Include honest states where they matter: a typed calculator error, a `Denied`
   switch result, `Glass: Unavailable`.
6. Do not annotate a screenshot with anything that is not visible in that same
   screenshot.
7. Store new captures under `docs/alpha/screenshots/<area>/` and add the path and
   alt text to the table above before using it.

## Still needed

- [ ] A Windows-native clipboard capture, to replace the WSL one in
      Windows-facing material.
- [ ] A capture of the action panel (Ctrl+K), since it is described in copy but
      not yet pictured in the cleared set.
- [ ] A capture of the compact vs expanded window pair, side by side, showing the
      native height difference.
- [ ] A capture of a typed calculator error, if one can be produced cleanly.
- [x] An Open Graph image for the repository — `assets/branding/ansa-social-1280x640.png`
      (also copied to `site/assets/social-preview.png` for the Pages site).
- [ ] A 3:1 profile header for X and a square avatar export.

Each of these must be captured, not composed. If a needed shot cannot be captured
honestly, cut the sentence that needs it rather than building an image.
