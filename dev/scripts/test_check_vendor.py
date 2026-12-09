#!/usr/bin/env python3
"""Fixture checks for the vendor preflight, including Python 3.9 grammar."""

import ast
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("check_vendor.py")


REG = 'registry+https://github.com/rust-lang/crates.io-index'
LOCK = (
    'version = 4\n'
    '[[package]]\nname = "foo"\nversion = "1.2.3"\nsource = "%s"\nchecksum = "abc"\n\n'
    '[[package]]\nname = "bar"\nversion = "0.4.0"\nsource = "%s"\nchecksum = "def"\n\n'
    '[[package]]\nname = "local"\nversion = "0.1.0"\n'
) % (REG, REG)


class VendorCheckTest(unittest.TestCase):
    def setUp(self):
        self._temp = tempfile.TemporaryDirectory()
        self.addCleanup(self._temp.cleanup)
        self.allowlist = Path(self._temp.name)
        self.lock = self.allowlist / "Cargo.lock"
        self.lock.write_text(LOCK)
        self.vendor = self.allowlist / "vendor"
        for name, checksum in (("foo-1.2.3", "abc"), ("bar-0.4.0", "def")):
            crate = self.vendor / name
            crate.mkdir(parents=True)
            (crate / ".cargo-checksum.json").write_text('{"package":"%s","files":{}}' % checksum)

    def run_check(self):
        return subprocess.run(
            [sys.executable, str(SCRIPT), str(self.allowlist)],
            capture_output=True, text=True, check=False,
        )

    def test_python_39_syntax(self):
        ast.parse(SCRIPT.read_text(), feature_version=(3, 9))

    def test_matching_tree_passes_and_path_package_is_not_expected(self):
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_wrong_checksum_names_the_script(self):
        (self.vendor / "foo-1.2.3" / ".cargo-checksum.json").write_text('{"package":"wrong"}')
        result = self.run_check()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("dev/scripts/vendor.sh", result.stderr)

    def test_stray_file_and_stale_version_fail(self):
        (self.vendor / ".DS_Store").write_text("")
        self.assertNotEqual(self.run_check().returncode, 0)
        (self.vendor / ".DS_Store").unlink()
        (self.vendor / "foo-1.2.3").rename(self.vendor / "foo-1.2.2")
        self.assertNotEqual(self.run_check().returncode, 0)

    def test_plain_file_named_like_an_expected_crate_fails(self):
        shutil.rmtree(self.vendor / "bar-0.4.0")
        (self.vendor / "bar-0.4.0").write_text("not a directory")
        result = self.run_check()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("bar-0.4.0: expected a directory", result.stderr)

    def test_symlinked_crate_dir_fails(self):
        real = self.allowlist / "elsewhere"
        (self.vendor / "bar-0.4.0").rename(real)
        try:
            (self.vendor / "bar-0.4.0").symlink_to(real, target_is_directory=True)
        except (OSError, NotImplementedError):
            self.skipTest("symlinks unavailable")
        result = self.run_check()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("bar-0.4.0: expected a directory", result.stderr)

    def test_parser_resets_on_other_tables_and_ignores_fields_outside_packages(self):
        # A [metadata] table after a registry package must not leak its fields into it,
        # and a stray registry-looking block outside [[package]] yields nothing.
        self.lock.write_text(
            LOCK
            + '\n[metadata]\nname = "ghost"\nversion = "9.9.9"\nsource = "%s"\nchecksum = "zzz"\n' % REG
        )
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.lock.write_text(
            'name = "ghost"\nversion = "9.9.9"\nsource = "%s"\nchecksum = "zzz"\n' % REG + LOCK
        )
        result = self.run_check()
        self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == "__main__":
    unittest.main()
