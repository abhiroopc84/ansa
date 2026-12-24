# Security policy

Ansa is an alpha desktop launcher that runs with your normal user privileges. It
is not a sandbox, it has not had an external security audit, and the binaries are
not code-signed. Treat it as software you are evaluating, not as a security
boundary for secrets.

## Reporting a vulnerability

**Do not open a public issue for an exploitable problem.**

Use GitHub's private vulnerability reporting for this repository:

1. Open <https://github.com/useansa/ansa/security/advisories/new>.
2. Describe the issue and its impact.
3. Include a minimal reproduction: version (`About Ansa` or the artifact name),
   Windows version, and the steps that trigger it.

That advisory is the only private channel that exists today. There is no
dedicated security e-mail address, no PGP key and no bug bounty. If the advisory
form is unavailable to you, open a *public* issue that says only "I need a
private security contact" and nothing about the vulnerability, and a maintainer
will open an advisory thread.

## What to expect

Ansa is maintained by volunteers. There is no SLA and no guaranteed response
time. A realistic expectation:

| Stage | Target |
|---|---|
| Acknowledgement that the report arrived | 7 days |
| Triage and severity assessment | 14 days |
| Fix in a prerelease build | best effort, dependent on severity |
| Public advisory and credit | after a fixed build is available |

You will be credited in the advisory unless you ask not to be.

## Supported versions

Only the newest prerelease receives fixes. There are no long-term support
branches, and there is no auto-update, so a fix only reaches you when you
download the next build.

| Version | Supported |
|---|---|
| `0.1.0-alpha.1` | yes, while it is the newest prerelease |
| anything older | no |

## Known limitations that are not vulnerabilities

These are documented, deliberate states, not reports to file:

- **The vault is user-bound, not passphrase-bound.** Clipboard history and
  secrets are sealed with DPAPI (Windows), Keychain or Secret Service (macOS,
  Linux). Any process already running as you can ask the OS to unseal them.
  `lock()` is a session gate, not cryptographic re-authentication.
- **Scripts are trusted local code.** A script you add runs with your privileges
  and is not sandboxed. Ansa does not ship a script runtime the user did not
  write.
- **Snippets and quicklink records are unencrypted.** They must not hold secrets.
- **The binary is unsigned.** SmartScreen may warn. That is a distribution
  property, not a vulnerability.
- **Link preview performs an outbound request** to the host of a copied or
  selected link, under the bounds in [PRIVACY.md](PRIVACY.md). DNS rebinding and
  a hostile origin remain residual risks; there is no per-site opt-out yet.
- **The extension catalog and official plugins make host-mediated outbound
  requests.** Opening **Browse Extensions** or installing a package fetches
  `index.json`, `extension.json` and the SHA-256-pinned `extension.wasm` from
  `raw.githubusercontent.com/useansa/extensions` (no user data). The catalog
  index is bounded to 256 KiB, manifests to 32 KiB, and WASM binaries to 4 MiB;
  paths must be `<folder>/extension.json` and the binary digest must match.
  WebAssembly plugins execute under `wasmi` with **no imports**, a 32 MiB
  memory cap, 25 million fuel and bounded JSON I/O. They cannot open files,
  spawn processes, make network calls or read host memory directly. Every
  action/remote descriptor they return is parsed strictly and checked against
  declared permissions and `allowed_hosts`. A malicious catalog/plugin is a
  residual risk limited to misleading UI or exercising its declared
  capabilities; it cannot escape the WASM sandbox. GitHub requests go to
  `api.github.com` and use `ANSA_GITHUB_TOKEN` or `gh auth token` when
  available; public searches work without a token. Spotify catalog search uses a
  stored Spotify login or, when `ANSA_SPOTIFY_CLIENT_ID` and
  `ANSA_SPOTIFY_CLIENT_SECRET` are set, an in-memory Client Credentials token.
  Spotify login uses Authorization Code + PKCE with a public
  `ANSA_SPOTIFY_CLIENT_ID` and a loopback-only HTTP callback; it never uses a
  client secret or an embedded browser, binds an ephemeral port on `127.0.0.1`
  with the configured path, validates the one-time `state`, and seals tokens
  with `ansa-vault` under the `ansa-spotify-oauth` alias (no plaintext
  fallback). The callback listener is bounded, single-login and expires after 3
  minutes. Local processes running as the same user can call the loopback port
  or ask the OS vault to unseal tokens, matching the existing vault threat
  model. API responses remain untrusted display text; a malicious or compromised
  upstream is a residual risk. Third-party manifests cannot make requests or
  start login.
- **Official WebAssembly packages are capability-sandboxed; user manifests are
  declarative data.** Third-party user manifests can only open HTTPS URLs or
  copy text, and are rejected if they contain unknown actions or fields.
  Official packages installed from `useansa/extensions` contain code, but only
  as no-import WebAssembly validated by SHA-256 and host-checked actions: they
  may request allowlisted app links (`spotify:`), copy text, send four fixed OS
  media commands, save extension state, run the fixed Spotify login/logout vault
  actions, ask the host to GET an `allowed_hosts` URL, or request `brew` with
  validated argv via the supervised argv-only runner with no shell. The host,
  GitHub CLI, Spotify, and the `brew` executable you installed are trusted code;
  no native plugin or arbitrary third-party executable is loaded inside ansa.
- **AI, web search, MCP and CLI providers are opt-in network/process features.**
  They are off by default. When enabled they send prompts, attachments and tool
  data to the endpoints/servers/CLIs you configure. Prompts and MCP tool output
  are untrusted input; HTTP MCP servers and CLI providers run with your
  privileges subject to the restrictions in [PRIVACY.md](PRIVACY.md) and
  [crates/ai/README.md](crates/ai/README.md). MCP OAuth tokens and API keys are
  vault secrets, and MCP/Quick Actions settings are stored sealed outside the
  database and excluded from backups.- **Packaged (MSIX) application switching is unsupported** and reported as such.
- **Accessibility is unverified** (no screen-reader acceptance run).

The full engineering list is maintained with the release records.

## Security properties the code does try to hold

- **Never build a shell command from metadata.** Application launch passes one
  validated `.lnk`/`.exe` path, or a validated `shell:AppsFolder\<AUMID>`, to the
  shell. Quicklinks resolve inert target data and never invoke a shell; unknown
  and executable extensions are denied for the `DefaultApp` opener. Extension
  manifests are bounded JSON parsed with unknown fields denied; Homebrew
  arguments are validated and passed as a direct argv vector to the supervised
  runner; `open_uri` refuses web, file, script and settings schemes and requires
  an explicit allowlist; media controls accept only four fixed commands; API
  workers request only fixed HTTPS API endpoints with bounded responses and
  in-memory tokens.
- **No elevation.** Ansa refuses to require administrator rights and never
  instructs the user to bypass an OS restriction by running elevated. If a
  feature needs elevation, that feature does not run.
- **Secrets have one store.** Credentials go through the vault (DPAPI /
  Keychain / Secret Service with XChaCha20-Poly1305); there is no plaintext
  fallback. Storage keeps secret *references*, not secret values.
- **Uncertain effects are not retried.** The action registry reconciles an
  ambiguous outcome instead of repeating a consequential action, and requires an
  explicit confirmation for application and quicklink launches.
- **Previews are untrusted input.** Fetched text is display-only; images are
  decoded, resized and re-encoded; private, loopback and link-local hosts are
  refused on the first request and on every redirect.
- **Logs carry no content.** No query text, clipboard body or file content is
  written to a log.
- **AI is disabled until switched on.** No AI commands are registered and no
  chat history is written while the master switch is off. Base URLs require
  HTTPS except loopback, API keys are bound to their base URL, and CLI replies
  run in ephemeral per-reply directories that are deleted afterwards. MCP
  servers do not execute while MCP is off, and tools are offered only to
  API/Codex/Claude-capable models under the configured trust policy.
- **Selection capture respects secure fields.** Quick Actions exclude password
  fields and secure input on Windows and macOS; Linux reports Wayland background
  capture as unsupported. Captures are serialized one at a time.
- **Dependency inventory is generated and checked.** `scripts/dependencies/inventory.py`
  emits and verifies an SPDX document from `Cargo.lock`; CI fails when it is
  stale.

## Supply chain

- CI runs from a locked dependency graph (`--locked`) and does not persist
  checkout credentials.
- `cargo-audit`/`cargo-deny` are **not** wired into CI yet, and there is no
  `rustsec` advisory gate; dependency advisories are reviewed by hand. This is a
  known release gap.
- Release artifacts are built by GitHub Actions from a tagged commit and
  published with SHA-256 checksums. Verify before running:

  ```powershell
  Get-FileHash .\ANSA-Setup-0.1.0-alpha.1-x64.exe -Algorithm SHA256
  ```

  Compare the value with `SHA256SUMS.txt` in the same release.
- No code signing certificate exists yet, so there is no signature to verify.

## Changes to this policy

This file is versioned with the code; security-relevant changes are noted in
[CHANGELOG.md](CHANGELOG.md).
