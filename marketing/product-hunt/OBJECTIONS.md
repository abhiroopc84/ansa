# Objections and answers

The replies you will actually need. Each answer is true as the code stands, and
each one names the limit rather than dodging it. If an answer would need a number
we do not have, the answer has no number.

| Objection | Answer | Do not say |
| --- | --- | --- |
| "This is a Raycast clone." | Raycast compatibility is not a goal and not implemented. There is no extension runtime, no macOS build, no cloud account. Ansa is Windows 11 x64 only, native GPUI, Apache-2.0. | "Better than Raycast", "Raycast for Windows". |
| "Why would I use this over PowerToys Run / Everything / the Start menu?" | Those are good at what they do. Ansa's difference is the shape of the whole thing: deterministic tiered ranking with a published corpus, a typed action registry that reports `Denied`/`Unverified` instead of guessing, offline typed arithmetic with units, and no webview. If you only need app launch, the built-in search is fine. | Any speed or feature comparison. There are no benchmarks. |
| "Windows only? That's a dealbreaker." | Correct, and it will stay that way for this alpha. macOS and Linux adapters exist in the tree and are cross-compile checked, but they have not passed native acceptance and are not supported. No timeline is promised. | "Linux soon", "macOS is coming". |
| "Why isn't it signed?" | No certificate. SmartScreen will warn on first run, and that is documented in the release notes and the installer readme. Checksums are published; the source builds. | "It's safe, just click through." |
| "No auto-update is a security problem." | It is a real tradeoff: no update channel means fixes arrive when you download them. Auto-update is not implemented in this alpha. | "We'll add it soon" as a promise with a date. |
| "You can run scripts? That's a backdoor." | Scripts are stored locally and run with your privileges, unsandboxed, and that is stated in the README, the limitations file and the UI copy. Ansa is not a privilege boundary and does not pretend to be one. | "Sandboxed", "safe by design". |
| "Is my clipboard encrypted?" | Sealed with Windows DPAPI. DPAPI is user-bound: any process running as you can decrypt it. `lock()` is a session gate, not re-authentication. | "Encrypted", "zero-knowledge", "vault-grade". |
| "Does it phone home?" | No telemetry, no account, no crash reporting. One outbound HTTP(S) request exists: preview metadata for a copied or selected link, public hosts only, bounded sizes and timeouts, no credentials, no query text logged. | "100% offline" — it is not, and the exception is the honest part. |
| "No extensions means it's limited." | Yes. There is no extension runtime and no MCP or agent execution. The bet is that a small set of local actions done properly beats a plugin surface this alpha cannot secure. | "Extensions are planned for v1" with a date. |
| "Alpha means it will eat my data." | It writes to `%LOCALAPPDATA%\Ansa` with SQLite, WAL and transactional migrations, and uninstall leaves the folder so a reinstall keeps settings. Storage-layer migration and write paths have subprocess-kill tests; the desktop has not run a full crash/restart dogfood drill. | "Battle-tested", "production-grade". |
| "No accessibility support?" | No screen-reader acceptance run has been performed, so no conformance is claimed. Keyboard-only navigation is implemented throughout. That is not the same thing and the README says so. | "Fully accessible". |
| "How fast is it?" | No performance parity benchmarks exist and none are claimed. Search results render through a virtualized list, so the list does not grow with result count. | Any millisecond figure. |
| "Who else uses it?" | Unknown, deliberately: there is no telemetry, so there is no user count to quote. It is a first public alpha. | "Thousands of users", any community size claim. |
| "Is there a community?" | No Discord yet, no social accounts until they are created. GitHub issues are the support channel. | Inviting people to a server that does not exist. |
| "Why GPUI? Why not Tauri/Electron?" | No webview is the point: a native Rust interface over a separable Rust core, so search and calculator logic is testable without a renderer. The tradeoff is that GPUI is young and the accessibility story is unfinished, which is an open gate in the repo. | "GPUI is better than Electron" as a general claim. |
| "Can I get a build for ARM64?" | Not in this alpha. Windows 11 x64 only. | "Should work" — untested is untested. |
| "Will you take a PR for <big feature>?" | Maybe, but the open gates are accessibility acceptance, human dogfooding, installer acceptance and signing, in that order. A new surface before those is likely to be declined. | "Absolutely, send it." |

## Reply style

- One claim per sentence, and the limit in the same paragraph.
- If the objection is correct, say "yes, that's true" before adding anything.
- If you do not know, say so and open an issue. Do not estimate.
- Never argue about a competitor's product, only about Ansa's own behaviour.
- Close with a concrete next step: a file path, an issue link, or "not planned".
