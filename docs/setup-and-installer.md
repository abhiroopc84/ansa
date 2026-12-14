# Setup and installer

The Windows installer and the app's first-run setup card share one design
language, so the handoff from "installed" to "configured" reads as one flow
rather than two products.

The reference for both is the dark, keyboard-first onboarding set in
`design-reference/installer-onboarding/`. The reference accents in red; this
build is monotone, so every accent is expressed as a lighter grey and emphasis
comes from tone, weight and spacing only.

## The shared language

| Element | Rule |
| --- | --- |
| Canvas | Flat near-black (`#0F0F0F` installer, `#101010` app canvas) |
| Surface | One centred card in the app; full-bleed pages in the installer |
| Type | Geist for labels and copy, Geist Mono for chords, status and the step count, Micro 5 only for the `>>` prompt mark |
| Rows | Label plus one muted line, 48 logical px in the app, 56 in the installer; a hairline separates rows, never a box |
| Right column | Keycaps, toggles and value pills all align to one right edge; the selection dot column is always reserved |
| Footer | Progress on the left, keyboard hints on the right: `Back Esc`, then the primary action with `Enter` |
| Accent | None. Emphasis is text at high opacity, selection is `text` at 7% over the surface |

## Installer (`installer/ansa.iss`, `installer/wizard.iss`)

Four drawn pages plus Inno's own download/progress machinery underneath:

1. **Install** — "Install ansa." / "Then press Ctrl + Space." with the shortcut
   key caps, a wide primary button, install scope, `Customize`, and the license
   row. `Enter` installs.
2. **Customize** — install scope, location, shortcut, sign-in and desktop
   options. Rows carry a helper line; every right-side control sits on the label
   line. Optional shortcuts are off by default.
3. **Installing** — the percentage in bold, a 36-segment bar across the content
   column, and the live Inno status line under a `>>` prompt.
4. **Installed** — "Installed. One last thing —" / "Press it now." with `Ctrl`
   and `Space` key caps that are themselves the *Open Ansa* target, plus
   `Close without opening`.

Keyboard behaviour matches the app: arrows move between actions, `Enter` runs
the focused one, `Esc` returns to the landing page. `WizardForm.CancelButton.Cancel`
is cleared while the custom surface is up — otherwise one `Esc` both went back a
page and raised the exit prompt.

Options the app does not implement are absent rather than disabled: there is no
"Everyone · admin" install, no "Add CLI to PATH" task, and the shortcut is shown
as a value with "change it later in Ansa" instead of a fake editor. The license
text is read from the installer's own `LICENSE` copy, because Inno's license page
is skipped and its memo is empty at that point.

## App setup card (`crates/ui-gpui/src/setup_surface.rs`)

Three steps — welcome, shortcut, launch test — drawn as one centred 600×400 card
on the launcher window:

- **Rows are choices; the footer is navigation.** `Close`, `Skip` and `Reset`
  live in the footer, so the list never mixes an option with a way out. The
  footer names the keyboard confirmation (`Begin`, `Select`, `Finish`), not the
  row underneath it.
- **The card never resizes between steps.** Fixed height, fixed row height, and
  one inset grid shared by header, body and footer, so a step change swaps
  content instead of shifting it.
- **Step changes fade in** (150 ms) and the prompt caret pulses
  (`pulsating_between`, 1.1 s) so the caret reads as a terminal prompt rather
  than a stray glyph.
- **Recording replaces the list** instead of appending a sixth row: one
  instruction, `Esc` to cancel, no row moves. Rows are 8 px apart so each choice
  reads as its own card rather than one continuous stack.
- **The recorder owns the keyboard.** Pressing the Windows key during recording
  used to open Start, drop the launcher and lose the session. On Windows the
  recorder now installs a low-level keyboard hook for the duration: keys are
  swallowed, so no other application reacts, and read back by the UI
  (`crates/platform-windows/src/grab.rs`, `crates/ui-gpui/src/recorder.rs`). The
  camera is leased — every read extends a five-second deadline, and it passes
  keys through once the deadline lapses or the UI stops draining, so a stalled
  launcher can never leave the keyboard captured. `Win+Space` records as
  `Win + Space`; a lone modifier explains itself in place ("A modifier alone is
  not a global shortcut…") instead of ending the recording.
- **Dismissing the launcher no longer discards setup.** Re-summoning returns to
  the same step, and hiding stops the camera so a hidden window never holds the
  keyboard.
- **Hints are only written when they add information** — "Registered now",
  "Default", "Press a key combination" — rather than repeating "Enter to use it"
  on every row. Finishing without a verified launch says so: *Finish without
  testing · Records a skipped launch test*.

A fresh profile opens the card on launch, not only from the installer's `--setup`
argument, so starting Ansa from Start or Explorer still lands on first-run setup.
Completing it stops it from reopening.

The desktop binary is built with `windows_subsystem = "windows"`. As a console
application it allocated a terminal behind the launcher, and closing that
terminal killed Ansa; a GUI-subsystem app never allocates one, and
`attach_parent_console` borrows a launching terminal's console so shell and CI
output still arrives. Verify the shipped exe, not just the source: read the PE
subsystem (`2` = GUI) before shipping.

## Windows key tap (`crates/platform-windows/src/win_tap.rs`)

`RegisterHotKey` cannot take the Windows key — the shell owns it, so a
registration for `VK_LWIN`/`VK_RWIN` fails. A single tap still works through a
low-level hook that swallows only the *release* of a clean press-release (no
other key or modifier in between): the press and every chord pass through, so
`Win + E` and `Win + Shift + S` keep working while the tap that would open Start
becomes a launcher toggle instead.

Two details make it reliable. Swallowing a release leaves the system believing
the key is still held, so Windows injects a corrective press/release pair at the
next key: those events carry `LLKHF_INJECTED` and are ignored, otherwise the
next tap counts as a chord and is lost. And the detector is leased like the
recorder — an expired lease passes the release to Start, so a wedged launcher
can never eat the Windows key. The preference is `bare_win` (Settings → _Windows
key tap_, on by default); toggling it installs or drops the hook live.

## Verification

- `scripts/installer-preview/preview.iss` compiles `installer/wizard.iss` into a
  throwaway installer (own AppId, `%LOCALAPPDATA%\AnsaPreview`) with a two-file
  payload and a 1.5 s pause before the file copy.
- `scripts/installer-preview/capture.ps1` clicks through that preview with real
  mouse events and writes every page to `outputs/installer/`:
  `installer-install.png`, `installer-license.png`, `installer-customize.png`,
  `installer-customize-toggled.png`, `installer-installing-NN.png`,
  `installer-done.png`. Verified on Windows 11 at 133% scaling; the wizard
  window measures 960×635 device px (720×476 logical).
- `scripts/capture-setup-surface.ps1` drives the app's own card with posted keys
  and writes `outputs/setup-surface/setup-welcome.png`, `setup-shortcut.png`,
  `setup-launch.png` and `setup-shortcut-unavailable.png`. The committed copies
  live in `docs/alpha/screenshots/setup/`.
- `ansa-desktop --interaction-smoke-test` passes its 102 stages with the new
  surface, including the setup journey and the Back/Escape paths.
- First-run behaviour checked directly: a scratch profile launched without
  `--setup` opens the card, and after completing it the same profile opens the
  launcher home instead.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked
  -- -D warnings` and `cargo test --workspace --locked` pass.
