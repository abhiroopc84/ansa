# Architecture

Ansa is a Rust workspace: a renderer-independent core, a set of platform and
feature crates, and one native GPUI desktop shell. The split exists so that
search, storage, ranking and policy can be tested without a window, and so that a
future second renderer does not have to reimplement the product.

```
apps/desktop ──► crates/ui-gpui ──► crates/alpha ──► feature crates ──► crates/core
     │                │                                                      │
     │                └──► crates/ui-components (GPUI widgets)                ├──► crates/search
     │                                                                        ├──► crates/registry
apps/cli ─────────────┴──► crates/alpha ───────────────────────────────────────┴──► crates/domain
                                                                                    crates/platform-api ──► crates/platform-windows
```

## Invariants

These are the rules a review will hold a change to:

1. **The core renders nothing.** `domain`, `search`, `core`, `registry`,
   `coordinator`, `storage`, `quicklinks`, `emoji`, `onboarding`, `snippets`,
   `scripts`, `vault` and `clipboard` have no `gpui` dependency. A `cfg(target_os)`
   in `core` is a design smell; platform differences belong in `platform-api`.
2. **One execution path.** User-initiated actions go through the typed registry:
   prepare → authorize → execute → reconcile. No caller launches an application
   or a script by side effect.
3. **No shell construction from metadata.** A launch passes one validated path, or
   a validated `shell:AppsFolder\<AUMID>`, to the OS. Quicklinks resolve inert
   data. There is no `cmd.exe`/PowerShell string built from stored or discovered
   values anywhere.
4. **Truthful outcomes.** `Unverified` and `Denied` exist because reporting them
   is more useful than a boolean. Nothing upgrades an unconfirmed effect to
   success.
5. **Selection is a snapshot, not a reference.** The action panel binds to the
   query token and identity it opened against, and revalidates before running, so
   a keystroke or a background refresh cannot retarget an action.
6. **Late work cannot win.** Query revisions and invocation tokens reject stale
   provider batches instead of letting an old result overwrite a new query.
7. **Storage has one writer.** A single actor owns the database, WAL mode, typed
   migrations, and the single-instance lock. Nothing else opens the file.
8. **Secrets are sealed or absent.** Vault payloads are DPAPI/Keychain/Secret
   Service-bound; there is no plaintext fallback and no "temporary" plaintext
   write.

## Crates

| Crate | Role |
|---|---|
| `domain` | Stable identities, command/capability vocabulary, typed errors. No I/O. |
| `search` | Deterministic tiered ranking (exact, prefix, token, fuzzy…), golden corpus. |
| `core` | `Engine`: catalog, query, ranked results, stable selection, action panel, view stack, revision tokens. |
| `registry` | Prepare/authorize/execute/reconcile for every command kind; opaque refs, capabilities, pending-operation blocking, bounded tombstones. |
| `coordinator` | Bounded provider fan-out with revisions, deadlines, quotas, cancellation. Deliberately clock-free: the caller supplies the logical tick. |
| `storage` | One-writer SQLite actor: WAL, transactional migrations, revisioned settings, records, secret refs, separate cache DB, verified backup/restore, identity-keyed single-instance lock. |
| `quicklinks` | Quicklink model, RFC 3986 encoding, scheme/path/opener policy, preview/commit fingerprint, versioned import/export. Inert output only. |
| `emoji` | Embedded, licensed Unicode 16.0 dataset (139 entries), grapheme-validated, offline. |
| `onboarding` | First-run Welcome → Shortcut → TryLaunch → Integrations → Done model with recoverable shortcut conflicts. |
| `snippets` | Bounded snippet records, deterministic placeholder expansion, checked insertion. |
| `scripts` | Script records plus supervised process-tree execution with streamed output and bounded cancellation. |
| `vault` | OS-sealed secret storage (DPAPI / Keychain / Secret Service), XChaCha20-Poly1305, Argon2id passphrase and memory-only modes. |
| `clipboard` | Snapshot model, privacy markers, sensitive filtering, quotas, sealed history, crash-safe locks, checked insertion. |
| `tools` | Frozen `Tool` contract (name, schema, approval, execute) for future agent/MCP work. No execution path ships. |
| `platform-api` | Host contract: app discovery, launch/switch outcomes, focus, hotkeys, clipboard surface, window operations, lifecycle. |
| `platform-windows` | The implemented host: Start Menu + packaged discovery, bounded Shell Link parser, launch-or-switch, focus, ICO extraction, hotkey registration, Win32 window ops, elevation checks. |
| `ui-components` | Owned GPUI widgets (text input with IME transaction boundaries, themed controls) that depend only on the pinned GPUI. |
| `ui-gpui` | The desktop shell: window lifecycle, presentation modes, home, feature surfaces, keyboard routing, appearance, and the GPUI Kit component theme adapter. |
| `alpha` | Composition root (`DailyDriver`) that wires catalog, storage, vault, clipboard, snippets, scripts, quicklinks and onboarding together; also the deterministic harness. |
| `apps/cli` | The same core without a window. |
| `apps/desktop` | Nine lines: call the shell, map the error to an exit code. Owns the Windows icon/version resource via `build.rs`. |

## How a keystroke becomes a launch

1. `ui-gpui::input` receives the text change (IME composition is gated: no
   commit while composing).
2. `core::Engine` bumps the query revision and asks the registered providers.
3. `search` ranks locally; feature providers join the same merge path through
   `alpha`, so snippets, scripts, clipboard and windows are not a special case.
4. `core` reconciles the batch: if the revision moved, the batch is dropped.
5. `ui-gpui` renders the result rows; the selection is stable by command identity.
6. `Ctrl+K` snapshots the target into the action panel.
7. `Enter` routes to `dispatch`, which asks `registry` to prepare the action, then
   authorizes it (capability + explicit confirmation for consequential kinds),
   executes it through `platform-api`, and reconciles the outcome into a typed
   `LaunchOutcome`.
8. Only a positive, observed outcome dismisses the launcher.

## Presentation model

`ui-gpui` derives one of three presentations from window mode, query, child
surface and manual override:

| Presentation | Height | Contents |
|---|---|---|
| `SearchOnly` | header only | field, hint |
| `FavoritesStrip` | header + strip | field, favourites row |
| `Expanded` | full | field, home or results, footer |

Native resize is a platform call, not a CSS trick. Glass uses GPUI's
`WindowBackgroundAppearance::Blurred` across Windows, macOS and Wayland. On
Windows 11 the vendored `gpui_platform_windows` patch maps that request to DWM's
Desktop Acrylic backdrop; the rounded window region clips it to the panel
silhouette (matched to DWM's 8 logical-pixel corner rounding), with an opaque
fallback when effects are unavailable. The window is the rounded panel itself.

## Trust boundaries

| Boundary | Posture |
|---|---|
| Discovered shortcuts and AUMIDs | Untrusted input; parsed with a bounded parser, identity-keyed, never executed as a string |
| Quicklink targets | Inert data; HTTP(S) or opt-in local path; executable/unknown extensions denied for `DefaultApp` |
| Fetched link previews | Untrusted display text; bounded size/time, private hosts refused, images re-encoded |
| Scripts | Trusted local code, explicitly not sandboxed, run with the user's privileges |
| Clipboard history | Sealed at rest, filtered heuristically, never transmitted |
| Vault | OS-bound sealing; user-bound, not passphrase-bound |
| Updates | Not implemented. There is no update channel to attack yet, and no unsigned silent install path. |

## What the architecture deliberately does not have

- No async runtime in the core: coordination is tick-driven and deterministic.
- No web layer, no webview, no JS runtime in the product.
- No extension runtime, no MCP execution, no agent loop.
- No cloud service, no account, no remote configuration.

Deeper history lives in [docs/adr/](adr/): the foundation decision, the reuse
evaluation, and the accessibility investigation.
