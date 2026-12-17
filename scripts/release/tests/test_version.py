"""Tests for the release-version invariant checker.

Run from the repository root:

    python -m unittest discover -s scripts/release/tests -v
"""

from __future__ import annotations

import importlib.util
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
TOOL = ROOT / "scripts" / "release" / "version.py"


def load_tool_module():
    spec = importlib.util.spec_from_file_location("ansa_version", TOOL)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {TOOL}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


version = load_tool_module()


class ParseTests(unittest.TestCase):
    def test_accepts_a_plain_semver(self):
        self.assertIsNotNone(version.parse("1.4.2"))

    def test_accepts_a_prerelease(self):
        self.assertIsNotNone(version.parse("0.1.0-alpha.1"))

    def test_rejects_a_partial_version(self):
        with self.assertRaises(version.VersionError):
            version.parse("1.4")

    def test_rejects_free_text(self):
        with self.assertRaises(version.VersionError):
            version.parse("nightly")

    def test_windows_form_is_four_numeric_fields(self):
        self.assertEqual(version.windows_numeric("1.4.2"), "1.4.2.0")
        self.assertEqual(version.windows_numeric("0.1.0-alpha.1"), "0.1.0.0")


class WorkspaceAgreementTests(unittest.TestCase):
    def _fixture(self, release: str, workspace: str) -> tuple[Path, Path]:
        directory = Path(tempfile.mkdtemp())
        version_file = directory / "VERSION"
        version_file.write_text(release + "\n", encoding="utf-8")
        manifest = directory / "Cargo.toml"
        manifest.write_text(
            f'[workspace.package]\nversion = "{workspace}"\n', encoding="utf-8"
        )
        return version_file, manifest

    def _check(self, release: str, workspace: str, tag: str | None = None):
        version_file, manifest = self._fixture(release, workspace)
        original_file, original_manifest = version.VERSION_FILE, version.WORKSPACE_MANIFEST
        version.VERSION_FILE, version.WORKSPACE_MANIFEST = version_file, manifest
        try:
            return version.check(tag)
        finally:
            version.VERSION_FILE, version.WORKSPACE_MANIFEST = original_file, original_manifest

    def test_a_prerelease_may_sit_on_a_plain_core(self):
        self.assertEqual(
            self._check("0.1.0-alpha.1", "0.1.0"), ("0.1.0-alpha.1", "0.1.0.0")
        )

    def test_a_core_mismatch_is_rejected(self):
        with self.assertRaises(version.VersionError):
            self._check("0.2.0-alpha.1", "0.1.0")

    def test_a_matching_tag_is_accepted(self):
        self.assertEqual(
            self._check("0.1.0-alpha.1", "0.1.0", "v0.1.0-alpha.1")[0],
            "0.1.0-alpha.1",
        )

    def test_a_stale_tag_is_rejected(self):
        with self.assertRaises(version.VersionError):
            self._check("0.1.0-alpha.1", "0.1.0", "v0.0.9")


class RepositoryTests(unittest.TestCase):
    def test_the_checked_in_version_files_agree(self):
        release, numeric = version.check()
        self.assertTrue(release.startswith("0."))
        self.assertRegex(numeric, r"^\d+\.\d+\.\d+\.\d+$")


if __name__ == "__main__":
    unittest.main()
