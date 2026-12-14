# Contributing to Ansa

Thanks for considering it. Ansa is a Rust workspace: a renderer-independent core
plus a native GPUI interface, with Windows as the only natively accepted desktop
platform. Everything here is run by volunteers, so a focused, tested change lands
much faster than a broad one.

- [Ways to contribute](#ways-to-contribute)
- [Before you start](#before-you-start)
- [Development setup](#development-setup)
- [The change loop](#the-change-loop)
- [What a good pull request contains](#what-a-good-pull-request-contains)
- [Code conventions](#code-conventions)
- [Testing expectations](#testing-expectations)
- [Commit and branch conventions](#commit-and-branch-conventions)
- [Documentation and claims](#documentation-and-claims)
- [Review](#review)
- [Security and conduct](#security-and-conduct)

## Ways to contribute

- **Report a bug** with the [bug form](.github/ISSUE_TEMPLATE/bug_report.yml).
  A reproducible report with your version, Windows build and the exact steps is
  worth more than a fix.
- **Fix a `good first issue`.** These are scoped to one crate and have the
  relevant files named.
- **Improve the docs.** If a page misdescribes what the code does, that is a bug.
  Documentation changes go through the same checks as code.
- **Add tests.** The `fix` label often means "no test proved this"; a
  regression test is a complete contribution on its own.
- **Design and accessibility.** Screenshots with a measured critique (contrast,
  spacing, focus order) are welcome; see [the framework gate](docs/framework-gate.md)
  for what is currently blocked.
- **Translations**: not yet. The UI strings are not externalised; do not start a
  translation project before that lands.

You do not need permission to open an issue, and you do not need to ask before
starting work on a `good first issue`.

## Before you start

Read, in this order:

1. [README.md](README.md) — what the product is and what it deliberately is not.
2. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — crate boundaries and the
   non-negotiable ones (renderer-independent core, no shell construction, no
   network in the search path).
3. [docs/alpha/known-limitations.md](docs/alpha/known-limitations.md) — the
   current honest gaps. If your idea is on that list, say so in the issue.
4. [docs/PRODUCTION_READINESS.md](docs/PRODUCTION_READINESS.md) — what is
   blocking a release right now.

For a change larger than a bug fix, open an issue first and describe the
behaviour you want. Architectural changes (new crate, new dependency, new
persistence format, anything touching `crates/vault`, `crates/clipboard` or the
update path) need agreement before code, because they change the trust boundary.

## Development setup

Windows 11 with Rust 1.100.1 (pinned by `rust-toolchain.toml`), the Visual Studio
C++ Build Tools, the Windows SDK, and the native libraries GPUI needs. Full
instructions, including the Python tooling and the Linux/macOS cross-check
commands, are in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md).

```powershell
rustup toolchain install 1.100.1
cargo test --workspace --locked
cargo run --locked -p ansa-desktop
```

`pwsh -File scripts/validate.ps1` runs the same gates CI runs.

## The change loop

1. Branch from `main`.
2. Write the failing test first for a bug fix (the repository has no
   test-after culture: a `fix` without a test is treated as unproven).
3. Make the smallest change that fixes the root cause, not the symptom. If a
   sibling call path has the same flaw, fix the class.
4. Run the focused tests while you iterate, then the full gate before pushing.
5. Update the documentation the change makes stale — including
   `docs/alpha/known-limitations.md` when you remove a limitation, and
   `CHANGELOG.md` under `[Unreleased]`.
6. If you change `Cargo.toml` dependencies, regenerate the inventory:
   `python scripts/dependencies/inventory.py`.

## What a good pull request contains

- One logical change. Unrelated cleanups, renames and reformatting make review
  harder and are usually asked to be split out.
- A description that states: the problem, the approach, what you verified (with
  the commands and their real output), and what you did **not** verify.
- A test that fails without the change, where a test is meaningful. For UI work,
  state which synthetic stage or screenshot covers it.
- No new dependency without a sentence justifying it against the stdlib and the
  existing crates.
- No secrets, tokens, personal paths, machine names or screenshots of someone
  else's data.
- No claim of a passing check you did not run. "Not run on real hardware" is a
  perfectly acceptable line in a pull request.

## Code conventions

- Rust 2024 edition, `cargo fmt` formatting, `clippy -D warnings` clean.
- Comments explain *why*, and are expected on security-relevant decisions
  (identity, capability, confirmation, untrusted input). Do not narrate what the
  next line does.
- Public items get doc comments. Error types are typed enums, not strings; user
  facing text is plain language, not `Debug` output.
- Keep the renderer-independent core free of `gpui` and of platform crates. A
  `cfg(target_os)` in `crates/core` is a design smell.
- Never construct a shell command from stored or discovered metadata.
- Never silently downgrade security: no plaintext secret fallback, no
  "unverified" outcome reported as success.
- Keep module size sane; the UI shell is already large. New surfaces get their
  own file under `crates/ui-gpui/src/`.

## Testing expectations

- Unit and integration tests: `cargo test --workspace --locked`.
- The synthetic launcher journey: `cargo run -p ansa-desktop -- --interaction-smoke-test`
  (debug builds only).
- Native startup: `cargo run -p ansa-desktop -- --smoke-test`.
- Python tooling: `python -m unittest discover -s scripts -p test_platform_acceptance_gate.py -v`,
  `python -m unittest discover -s scripts/dependencies/tests -v`,
  `python -m unittest discover -s scripts/release/tests -v`.
- Platform claims need native evidence. CI on Windows is not evidence for macOS
  or Linux behaviour, and a cross-target compile is not a native run. Say which
  one you did.

If a test is flaky, fix or quarantine it with an issue reference — do not
retry-loop it in CI.

## Commit and branch conventions

Conventional Commits, imperative mood, lower case after the colon:

```
fix(search): keep transposition matches above fuzzy noise
feat(clipboard): seal image payloads at capture time
docs(install): state that ARM64 runs the x64 build under emulation
test(storage): cover rollback failure on a full disk
```

Allowed types: `feat`, `fix`, `docs`, `test`, `perf`, `refactor`, `chore`, `ci`.
Scopes name the area (`search`, `clipboard`, `vault`, `ui`, `storage`, `release`,
`docs`, `ci`). Keep the subject under 72 characters; put the *why* in the body.

Branch names: `feat/<short-slug>`, `fix/<short-slug>`, `docs/<short-slug>`.

Do not rewrite published history, do not force-push a branch under review
without saying so, and do not commit build output (`target/`, `dist/`,
`outputs/`).

## Documentation and claims

The project's most valuable property is that its documentation is true. A pull
request that makes the product better while making the docs less accurate will be
rejected. Specifically:

- Do not describe a behaviour as supported unless it is implemented and
  verified. "Compile-checked only" is not "supported".
- Do not add a badge, screenshot or benchmark that was not produced by a real
  run.
- If you cannot verify something, write the limitation down instead of omitting
  it.
- Dead links and placeholder text are treated as bugs.

## Review

- A maintainer reviews for correctness, trust boundaries, tests and honesty.
- Expect questions about failure modes: what happens on a denied permission, a
  full disk, a corrupt database, a cancelled operation.
- Review comments are about the code. If a review is unkind, that is a
  Code-of-Conduct problem; see [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- Approved changes are squash-merged with the conventional-commit subject.

## Security and conduct

Report vulnerabilities privately through GitHub Security Advisories — see
[SECURITY.md](SECURITY.md). Never include clipboard contents, secrets or private
paths in a public issue.

Participation is governed by [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Support
questions belong in [SUPPORT.md](SUPPORT.md), not in the issue tracker.
