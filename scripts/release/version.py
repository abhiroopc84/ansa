#!/usr/bin/env python3
"""Check the single-release-version invariant for Ansa.

`VERSION` at the repository root is the released product version. It carries an
optional prerelease suffix (`0.1.0-alpha.1`) and drives release artifact names,
the Windows version resource embedded by `apps/desktop/build.rs` and the About
surface in the launcher.

Cargo cannot hold that string: intra-workspace path dependencies use caret
requirements (`version = "0.1.0"`), and Cargo rejects a prerelease for them with
"failed to select a version". `[workspace.package] version` therefore keeps the
semver core and this script proves the two agree.

Run from the repository root:

    python scripts/release/version.py --check
    python scripts/release/version.py --check --tag v0.1.0-alpha.1
    python scripts/release/version.py --print

Exits non-zero on any mismatch so CI and the packaging script stop before an
artifact is built with the wrong metadata.
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
VERSION_FILE = ROOT / "VERSION"
WORKSPACE_MANIFEST = ROOT / "Cargo.toml"

SEMVER = re.compile(
    r"^(?P<major>0|[1-9]\d*)\.(?P<minor>0|[1-9]\d*)\.(?P<patch>0|[1-9]\d*)"
    r"(?:-(?P<pre>0|[1-9]\d*|[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*"
    r"(?:\.(?:0|[1-9]\d*|[0-9A-Za-z-]*[A-Za-z-][0-9A-Za-z-]*))*))?"
    r"(?:\+(?P<build>[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$"
)


class VersionError(Exception):
    """A version invariant was violated."""


def read_release_version(path: Path | None = None) -> str:
    path = path or VERSION_FILE
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as error:
        raise VersionError(f"cannot read {path}: {error}") from error
    version = text.strip()
    if not version:
        raise VersionError(f"{path} is empty")
    return version


def read_workspace_version(path: Path | None = None) -> str:
    path = path or WORKSPACE_MANIFEST
    try:
        manifest = tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise VersionError(f"cannot read {path}: {error}") from error
    try:
        return str(manifest["workspace"]["package"]["version"])
    except KeyError as error:
        raise VersionError(f"{path} has no [workspace.package] version") from error


def parse(version: str) -> re.Match[str]:
    match = SEMVER.match(version)
    if match is None:
        raise VersionError(f"{version!r} is not a semantic version")
    return match


def windows_numeric(version: str) -> str:
    """Four-field numeric form used by the Windows version resource."""
    match = parse(version)
    return ".".join(
        [match["major"], match["minor"], match["patch"], "0"]
    )


def check(tag: str | None = None) -> tuple[str, str]:
    release = read_release_version()
    parse(release)
    workspace = read_workspace_version()
    core = ".".join(
        [parse(release)["major"], parse(release)["minor"], parse(release)["patch"]]
    )
    if core != workspace:
        raise VersionError(
            f"VERSION says {release} (core {core}) but the Cargo workspace is "
            f"{workspace}; update both, then regenerate the dependency inventory"
        )
    if tag is not None:
        expected = tag if tag.startswith("v") else f"v{tag}"
        if expected != f"v{release}":
            raise VersionError(
                f"tag {tag} does not match VERSION {release}; tag v{release} instead"
            )
    return release, windows_numeric(release)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--check",
        action="store_true",
        help="verify VERSION and the Cargo workspace version agree",
    )
    parser.add_argument("--tag", help="also require this tag to equal v<VERSION>")
    parser.add_argument("--print", action="store_true", help="print the version")
    parser.add_argument(
        "--print-windows", action="store_true", help="print the Windows numeric form"
    )
    arguments = parser.parse_args(argv)

    try:
        release, numeric = check(arguments.tag)
    except VersionError as error:
        print(f"version: {error}", file=sys.stderr)
        return 1

    if arguments.print:
        print(release)
    if arguments.print_windows:
        print(numeric)
    if arguments.check:
        print(f"version: {release} (Windows {numeric}); Cargo workspace agrees")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
