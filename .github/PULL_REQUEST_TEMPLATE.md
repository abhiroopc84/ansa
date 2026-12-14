## What this changes

<!-- The problem, the approach, and who is affected. Link the issue if there is one. -->

## Why this approach

<!-- Alternatives you rejected, and why. Note any new dependency. -->

## How it was verified

<!-- Real commands and real results. "Works" is not a verification. -->

```
cargo test --workspace --locked
pwsh -File scripts/validate.ps1 -Offline
```

## What was not verified

<!-- Hardware, platforms, screen readers, upgrade paths, race conditions... Say it plainly. -->

## Checklist

- [ ] One logical change (unrelated cleanups are split out)
- [ ] Test added or updated, and it fails without this change (or: explained why a test is not meaningful)
- [ ] `cargo fmt --all` and `cargo clippy --workspace --all-targets -- -D warnings` pass
- [ ] Documentation the change makes stale is updated, including `docs/KNOWN_LIMITATIONS.md` and `CHANGELOG.md` when relevant
- [ ] `python scripts/dependencies/inventory.py` run if a dependency changed
- [ ] No secrets, tokens, personal paths, machine names or screenshots of someone else's data
- [ ] No claim of a check I did not run

## Release impact

<!-- Does this change user-visible behaviour, a persisted format, the installer, the release workflow, or a security boundary? -->
