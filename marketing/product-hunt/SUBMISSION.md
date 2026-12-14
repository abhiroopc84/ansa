# Product Hunt submission

Listing does not exist yet. Create the maker account, then fill this in from the
live form — read the field limits on the form itself rather than a remembered
spec, they change.

## Fields

**Name**
Ansa

**Tagline** (fits the 60-character limit)
A local-first keyboard launcher for Windows

**Topics**
Productivity · Developer Tools · Windows · Open Source · Privacy

**Links**
- Website: https://github.com/ansalabs/ansa (the Pages site at
  https://ansalabs.github.io/ansa/ is planned but not live — do not enter it until
  it resolves)
- GitHub: https://github.com/ansalabs/ansa
- Pricing: Free

**Short description** (keep under 260 characters)

> A free, open-source keyboard launcher for Windows 11. Ctrl+Space, type, Enter.
> Search, calculator, clipboard history and snippets run locally. Native Rust and
> GPUI, no webview, no account, no telemetry. Alpha, unsigned, Windows 11 x64
> only.

**First comment**
Post [FOUNDER_COMMENT.md](FOUNDER_COMMENT.md) as the first comment immediately
after the listing goes live. Not an hour later.

**Maker**
Real name, real photo, real role ("built Ansa"). Not a logo as the avatar.

## Gallery

Five slots at most on most days; use these in this order. All are real captures
from the running app, frameless dark glass window.

1. `docs/alpha/screenshots/search/search-mixed.png`
   Caption: "Typing mixes apps, commands and your own entries in one ranked list."
2. `docs/alpha/screenshots/collections/snippets-populated.png`
   Caption: "Snippets live in local storage. Keyword search inside Ansa only."
3. `docs/alpha/screenshots/collections/scripts-populated.png`
   Caption: "Scripts run with your privileges. They are not sandboxed."
4. `docs/alpha/screenshots/window-management/window-actions.png`
   Caption: "Window actions: move, resize, focus, close."
5. `docs/alpha/screenshots/linux-wsl/04-clipboard-history.png`
   Caption: "Clipboard history, local only, with pause and private mode."
   Note: this capture came from a Linux/WSL session. It shows the clipboard
   surface, not the Windows DPAPI path — do not caption it as a Windows capture,
   or re-capture it on Windows first.

Export at whatever size the form asks for on the day. Do not letterbox a small
capture up to a large slot, and do not add badges or arrows to the images.

**Thumbnail:** `assets/branding/ansa-1024.png` (square crop of the mark on a dark
background; no text overlay).

## Description body (for the listing's long field, if offered)

Ansa is a keyboard launcher for Windows 11 that does not need a web runtime or an
account.

Press Ctrl+Space, type, press Enter. Application search is deterministic, ranked
through exact, prefix, token and fuzzy tiers, with a golden relevance corpus in
the repository and a held-out top-1 of 0.897. The results list is virtualized.
With nothing typed you get a home surface: active runs, your ordered favourites,
local suggestions and first-use commands.

It also does arithmetic offline — `=12*(3+4)`, `=10 km to mi` — with a bounded
grammar, typed errors and no shell evaluation. It searches 139 licensed Unicode
16.0 emoji and symbol entries. It keeps clipboard history sealed with Windows
DPAPI, with pause and private mode. It stores snippets and scripts locally;
scripts run with your privileges and are not sandboxed. It moves, resizes, focuses
and closes windows. It launches classic and packaged Windows apps, with
launch-or-switch for classic apps.

Everything is keyboard-only: arrows and Ctrl+N/Ctrl+P to move, Enter to act, Ctrl+K
for the action panel, Escape to close one layer at a time.

It is free, Apache-2.0, and written in Rust with a Rust GPUI interface. There is no
telemetry, no account, no sync, no extension runtime, no file search. The one
outbound request is preview metadata for a link you copied or selected.

This is `0.1.0-alpha.1`. Windows 11 x64 only. The installer is per-user and needs
no administrator rights; there is also a portable ZIP. The binary is not
code-signed, so SmartScreen may warn. There is no auto-update.

## What to prepare before submitting

- [ ] Maker account created and profile complete.
- [ ] Listing saved as a draft with all fields filled and the gallery uploaded.
- [ ] Founder comment pasted and proofread in the comment box, not typed live.
- [ ] Release live and all three links resolve logged out.
- [ ] Rules read: PH prohibits asking for upvotes, offering incentives, and
      creating multiple accounts to vote. No "support us" DMs.
- [ ] Someone available for six hours after go-live to answer comments.
- [ ] A short reply ready for "how is this different from <other launcher>": state
      facts about Ansa only (native GPUI, no webview, no extension runtime,
      Windows-only, no account), never a judgement about the other product.
