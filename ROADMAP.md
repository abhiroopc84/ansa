# Roadmap

Ansa is in a public **alpha**: `0.1.0-alpha.1`. This roadmap is ordered by what
blocks a stable release, not by what is most fun. Dates are deliberately absent —
there is no funded team, and a missed date is worse than no date. Each item says
what "done" means.

Each item below says what "done" means, and nothing here claims more than the
tests in this repository show.

## Now — closing the alpha gaps (blocks `0.1.0`)

1. **Dogfood the build for two consecutive weeks.**
   Done means: a dated log with real use, every keyboard/focus/summon regression
   filed and dispositioned in the issue tracker.
2. **Clean-machine acceptance.**
   Done means: install, first run, primary workflows, restart, settings
   persistence, uninstall and reinstall executed on a machine that never had a
   Rust toolchain, with the results recorded — including what the installer does
   when a previous version is running.
3. **Accessibility.**
   Done means: an NVDA or Narrator pass over the launcher and action panel with
   findings either fixed or documented as accepted gaps, plus a keyboard-only
   journey with no focus trap. Today this is unverified and is the largest
   usability risk in the product.
4. **Focus and summon reliability on physical hardware.**
   Done means: real re-focus after activation, real IME composition, real
   hotkey conflict handling on a physical keyboard — not the synthetic stages.
5. **Persist ranking signals.**
   Done means: favourites, usage counts and recency survive a restart and the
   private-mode contract is visible in the UI.
6. **Quicklink authoring in the desktop.**
   Done means: create/edit/preview/delete in the launcher, argument entry for
   templated URLs, and no CLI-only workflow left in the primary path.

## Next — file and window parity (targets `0.2`)

7. **File search.** Bounded, cancellable, index-free first pass over user-chosen
   roots; explicit scope, no whole-disk crawl by default.
8. **Desktop icon rendering** for discovered applications, from the existing ICO
   extraction path.
9. **Packaged (MSIX) application switching**, or a documented decision that it
   stays unsupported.
10. **Update check.** A signed manifest the user opts into, with signature
    verification and no silent install. Blocked on code signing.

## Later — the parts that need a stable base

11. **Code signing and notarisation.** Windows first; macOS when macOS support
    becomes a claim rather than an adapter.
12. **macOS and Linux native acceptance.** Lifecycle, focus, clipboard, vault and
    window paths on real hardware, one distribution format per platform.
13. **Extension or command plugins.** `0.1` ships a sandboxed WebAssembly
    plugin runtime and an in-app store that installs official Color Picker,
    Spotify, GitHub and Homebrew code packages on demand from
    [useansa/extensions](https://github.com/useansa/extensions), plus
    user-installed JSON manifests limited to HTTPS-open and copy actions. Each
    official extension is its own folder with Rust source, a SHA-256-pinned
    `extension.wasm`, and no imports in the `wasmi` sandbox. Spotify includes
    first-party Authorization Code + PKCE login with vault-sealed tokens.
    Third-party catalog hosting, background refresh, third-party OAuth and
    Raycast compatibility remain unplanned until a separately reviewed
    publishing/sandbox model exists; see [docs/extensions.md](docs/extensions.md).
14. **MCP / agent surfaces — initial opt-in slice landed.** AI providers,
    sealed chat history, Quick AI, AI Chat, web search, MCP servers with an
    explicit trust model and Quick Actions are implemented behind off-by-default
    switches. Still open: wider provider/platform acceptance, OAuth refresh and
    remote MCP compatibility testing, and native accessibility acceptance on
    macOS/Linux.
15. **Localisation.** Requires externalised strings first.

## Explicitly not planned

- An account system, sync service or cloud backend.
- Telemetry, analytics or crash reporting that leaves the machine by default.
- Raycast extension compatibility.
- A web or Electron build. The native renderer is the product.
- Mobile clients.

## How items leave this list

An item moves to "done" when the code and the tests agree and the evidence is
committed with the change.
An item is removed when it is rejected, with the reason recorded in an issue.
Suggestions that change this ordering are welcome as issues — say which item you
would move and why.
