"""Regression guard for the retired Linux libc/xattr compatibility pin.

History: ``libc`` 0.2.190 removed the deprecated-on-Linux ``ENOATTR`` alias
(rust-lang/libc#5401). Under GPUI 0.2.2, ``xattr`` 0.2.3 reached the graph
through ``gpui_http_client`` -> ``zed-async-tar`` and referenced
``::libc::ENOATTR`` unconditionally on unix targets, so Linux Clippy failed
with ``error[E0425]``. The bounded fix at the time was a lockfile-only
downgrade of ``libc`` to 0.2.189.

The GPUI 0.3 migration (2026-12-12) removed ``zed-async-tar`` and ``xattr``
from Cargo.lock entirely (``gpui_http_client`` 0.3.0 remains but no longer
depends on zed-async-tar), so the ENOATTR hazard chain is gone and the libc
pin is retired per the reopen procedure in
``docs/build/linux-compatibility.md``. This guard now asserts the new
invariant: the old chain stays absent and ``libc`` is a single crates.io
entry. If a future dependency update brings ``zed-async-tar``/``xattr 0.2``
back, these tests fail and the pin question must be revisited.

These tests use only ``Cargo.lock``, ``Cargo.toml`` text and the checked-in
compatibility record; they never run Cargo and add no dependencies. The
compatibility record is ``docs/build/linux-compatibility.md``.
"""

from __future__ import annotations

import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
LOCK = ROOT / "Cargo.lock"
CARGO_TOML = ROOT / "Cargo.toml"
DOC = ROOT / "docs" / "build" / "linux-compatibility.md"

CRATES_IO_SOURCE = "registry+https://github.com/rust-lang/crates.io-index"

GPUI_VERSION = "0.3.0"
# First libc release that removed the Linux ENOATTR alias. With the xattr
# chain gone, libc >= this is expected; a downgrade below it would mean the
# old hazard analysis may matter again.
FIRST_LIBC_WITHOUT_LINUX_ENOATTR = "0.2.190"

REMEDIATION = (
    "the GPUI 0.3 graph must not regain the gpui_http_client -> zed-async-tar "
    "-> xattr 0.2 chain (xattr references ::libc::ENOATTR, removed in libc "
    "0.2.190); if it does, revisit the libc pin per "
    "docs/build/linux-compatibility.md"
)

REQUIRED_DOC_FRAGMENTS = (
    "GPUI 0.3",
    "0.3.0",
    "gpui_http_client",
    "zed-async-tar",
    "xattr",
    "ENOATTR",
    "0.2.189",
    "0.2.190",
    "44072419286",
    "2026-12-12",
)


def version_tuple(version: str) -> tuple[int, ...]:
    return tuple(int(part) for part in version.split("."))


def parse_lockfile() -> list[dict[str, object]]:
    """Parse the subset of Cargo.lock v3 this guard needs."""

    data = tomllib.loads(LOCK.read_text(encoding="utf-8"))
    packages = data.get("package")
    if not isinstance(packages, list):
        raise AssertionError("Cargo.lock has no [[package]] array")
    return packages


def find_package(packages: list[dict[str, object]], name: str) -> list[dict[str, object]]:
    return [package for package in packages if package.get("name") == name]


def dependency_names(package: dict[str, object]) -> list[str]:
    edges = package.get("dependencies", [])
    assert isinstance(edges, list), f"{package['name']} has malformed dependencies"
    names = []
    for edge in edges:
        assert isinstance(edge, str), f"{package['name']} has a non-string dependency edge"
        names.append(edge.split(" ", 1)[0])
    return names


class LinuxCompatibilityLockTests(unittest.TestCase):
    def setUp(self) -> None:
        self.packages = parse_lockfile()

    def test_libc_is_single_registry_entry(self) -> None:
        libc = find_package(self.packages, "libc")
        self.assertEqual(
            len(libc),
            1,
            "Cargo.lock must contain exactly one libc package. " + REMEDIATION,
        )
        entry = libc[0]
        self.assertEqual(
            entry.get("source"),
            CRATES_IO_SOURCE,
            "libc must come from crates.io, not a git/path/vendored replacement",
        )
        self.assertRegex(str(entry.get("checksum")), r"^[0-9a-f]{64}$")
        version = str(entry.get("version"))
        self.assertGreaterEqual(
            version_tuple(version),
            version_tuple(FIRST_LIBC_WITHOUT_LINUX_ENOATTR),
            "libc fell below 0.2.190 after the pin was retired; "
            "confirm no xattr 0.2 chain needs ENOATTR. " + REMEDIATION,
        )

    def test_enoattr_chain_is_gone_under_gpui_0_3(self) -> None:
        gpui = find_package(self.packages, "gpui")
        http_client = find_package(self.packages, "gpui_http_client")
        async_tar = find_package(self.packages, "zed-async-tar")
        xattr = find_package(self.packages, "xattr")

        self.assertEqual(len(gpui), 1, "expected one locked gpui package")
        self.assertEqual(gpui[0].get("version"), GPUI_VERSION)
        self.assertEqual(
            len(async_tar),
            0,
            "zed-async-tar re-entered Cargo.lock; " + REMEDIATION,
        )
        self.assertEqual(
            len(xattr),
            0,
            "xattr re-entered Cargo.lock; " + REMEDIATION,
        )
        self.assertEqual(len(http_client), 1, "expected one locked gpui_http_client package")
        self.assertEqual(http_client[0].get("version"), GPUI_VERSION)
        self.assertNotIn(
            "zed-async-tar",
            dependency_names(http_client[0]),
            "gpui_http_client depends on zed-async-tar again; " + REMEDIATION,
        )

    def test_only_documented_windows_platform_patch_is_allowed(self) -> None:
        manifest = CARGO_TOML.read_text(encoding="utf-8")
        parsed = tomllib.loads(manifest)
        patches = parsed.get("patch", {})
        self.assertIsInstance(patches, dict)
        self.assertEqual(
            set(patches),
            {"crates-io"},
            "a [patch] source other than crates-io bypasses the reviewed resolution",
        )
        crates_io = patches.get("crates-io", {})
        self.assertEqual(
            crates_io,
            {"gpui_platform_windows": {"path": "vendor/gpui_platform_windows"}},
            "the only allowed [patch.crates-io] entry is the reviewed "
            "gpui_platform_windows Windows 11 backdrop patch",
        )
        self.assertNotIn(
            "paths =",
            manifest,
            "path/vendored dependency replacement is not part of this bounded fix",
        )
        for config in (ROOT / ".cargo" / "config.toml", ROOT / ".cargo" / "config"):
            if config.is_file():
                text = config.read_text(encoding="utf-8")
                self.assertNotIn("replace-with", text, f"{config} overrides a Cargo source")
                self.assertNotIn("[source.", text, f"{config} defines a Cargo source override")

    def test_compatibility_record_matches_the_lock(self) -> None:
        self.assertTrue(DOC.is_file(), "missing docs/build/linux-compatibility.md")
        text = DOC.read_text(encoding="utf-8")
        for fragment in REQUIRED_DOC_FRAGMENTS:
            self.assertIn(
                fragment,
                text,
                f"docs/build/linux-compatibility.md no longer records {fragment!r}; "
                "keep the retirement evidence and this guard together",
            )


if __name__ == "__main__":
    unittest.main()