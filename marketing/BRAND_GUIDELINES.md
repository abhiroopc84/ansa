# Brand guidelines

Short, because the product is short. These are the rules the rest of the kit is
written to.

## Name

- Write **Ansa**. One word, sentence case, no space, no hyphen.
- Not "ANSA", not "Ansa App", not "Ansa Launcher" in prose. The installer header
  may stay uppercase where it already is; body copy does not shout.
- First mention in a post or article: "Ansa, a free, open-source, local-first
  keyboard launcher for Windows."
- Never "the Ansa ecosystem", "the Ansa platform", "Ansa AI". There is no
  ecosystem, no platform business and no AI.

## Tagline

> A little less friction. A little more flow.

Use it exactly, with both full stops. It is a product tagline, not a slogan for
a company, and it should appear once per asset at most. Do not extend it, do not
add an exclamation mark, do not split it across two lines in body copy.

## Voice

Plain, specific, technical, unhurried. Written by someone who built the thing and
knows where it breaks.

- **First person singular** for founder posts ("I built", "I have not tested").
  **"Ansa"** as the actor for product descriptions ("Ansa ranks results
  locally").
- **Concrete over evocative.** "139 Unicode 16.0 emoji and symbol entries" beats
  "a rich emoji experience". "Held-out top-1 relevance 0.897" beats "great
  results".
- **State the limit in the same breath as the feature.** "Clipboard history is
  sealed with Windows DPAPI, which is user-bound: any process running as you can
  decrypt it." That sentence is the brand.
- **Short sentences.** If a sentence needs a comma splice to survive, cut it.

## Words we do not use

Blocked outright: revolutionary, game-changing, world's first, best-in-class,
seamless, effortless, magical, delight, supercharge, 10x, blazing, lightning-fast,
insanely, killer, disrupt, AI-powered, enterprise-grade, military-grade,
production-ready, secure by design, privacy-first (as an adjective claim — say
what actually happens instead), Raycast alternative.

Also blocked: any countdown, "limited spots", "don't miss out", "join thousands",
or a number of users.

Use instead: fast, local, small, offline, free, open source, auditable, readable,
bounded, explicit, deterministic.

## Claims discipline

Every factual sentence in a launch asset must trace to one of:

- a feature list entry in the repository `README.md`,
- a line in `docs/alpha/known-limitations.md`,
- `installer/README-FIRST.txt`,
- the version string in `VERSION`.

If it cannot be traced, it is deleted, not softened.

## Visual identity

- **Palette:** Oxocarbon, light and dark variants, both already in the app. Dark
  is the default. Pull exact values from the theme source in the UI crate rather
  than retyping hex codes from memory — the code is the palette.
- **Type:** Geist, bundled with the app. Do not substitute a different sans on
  top of a screenshot; do not set launch copy in Geist to imply it is a product
  surface.
- **Material:** the launcher is a frameless dark glass window with a native
  Windows 11 compositor backdrop. Rounded corners, no title bar, no window
  controls. Do not draw a fake title bar or fake window chrome onto a capture.
- **Mark:** `>>` — two pixel chevrons, set in **Micro 5**, the face the app
  itself paints (`visual::logo_mark`). It is a 7 × 3 unit grid: two-unit bars,
  one-unit arrow tips, one-unit gaps (`assets/branding/README.md` has the diagram).
  Never redraw it as a smooth chevron, never substitute an arrow glyph from another
  font, never use the word "arrow" to describe it — it is the Ansa mark.
- **Icon:** `assets/branding/ansa-icon.svg` (vector tile), `ansa-1024.png`,
  `ansa-512.png`, `ansa-256.png`, `ansa-128.png`, `ansa-64.png`, `ansa-32.png`,
  `ansa.ico` (Windows). Mark-only variants: `ansa-mark.svg`,
  `ansa-mark-dark.png`, `ansa-mark-light.png`. Social card:
  `ansa-social-1280x640.png`. Do not recolour, rotate, add a glow, or place the
  mark on a busy photographic background.

## Screenshot rules

1. Real captures only, from the running application. No composited mockups, no
   invented panels, no placeholder rows that suggest features which do not exist.
2. Reference repo-relative paths in copy and alt text, e.g.
   `docs/alpha/screenshots/search/search-mixed.png`.
3. Cropping to the window is fine. Adding annotations is fine only if the
   annotation describes something visible in that same capture.
4. Keep the honest parts in frame where relevant: a `Glass: Unavailable` status,
   a `Denied` switch result, a typed calculator error. Those are the product.
5. Retina/2x exports are fine, but never upscale a 1x capture to fake crispness.

## Naming the competition

Name a competitor only to state a factual difference, never a judgement.
"Ansa has no extension runtime" is allowed. "Ansa is faster than X" is not: there
are no parity benchmarks, so there is nothing to point at.
