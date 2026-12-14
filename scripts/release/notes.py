#!/usr/bin/env python3
"""Print the CHANGELOG section for one release, for use as GitHub release notes.

Usage:

    python scripts/release/notes.py --version 0.1.0-alpha.1
    python scripts/release/notes.py --version 0.1.0-alpha.1 --header

Exits non-zero when the version has no section, so a release cannot be published
with empty notes.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CHANGELOG = ROOT / "CHANGELOG.md"


def section(version: str, changelog: Path | None = None) -> str:
    """Return the body of the `## [version]` section, without its heading."""
    path = changelog or CHANGELOG
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except OSError as error:
        raise SystemExit(f"cannot read {path}: {error}") from error

    marker = f"[{version}]"
    start = None
    for index, line in enumerate(lines):
        if line.startswith("## ") and marker in line:
            start = index + 1
            break
    if start is None:
        raise SystemExit(f"CHANGELOG.md has no section for {version}")

    body: list[str] = []
    for line in lines[start:]:
        if line.startswith("## "):
            break
        body.append(line)
    text = "\n".join(body).strip()
    if not text:
        raise SystemExit(f"CHANGELOG.md section for {version} is empty")
    return text


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--version", required=True, help="released version")
    parser.add_argument(
        "--header", action="store_true", help="prepend the '# Ansa <version>' line"
    )
    arguments = parser.parse_args(argv)
    body = section(arguments.version)
    if arguments.header:
        print(f"# Ansa {arguments.version}\n")
    print(body)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
