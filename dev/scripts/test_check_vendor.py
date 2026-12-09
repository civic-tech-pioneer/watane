#!/usr/bin/env python3
"""Fixture checks for the vendor preflight, including Python 3.9 grammar."""

import ast
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("check_vendor.py")


class VendorCheckTest(unittest.TestCase):
    def test_python_39_syntax_and_vendor_cases(self):
        ast.parse(SCRIPT.read_text(), feature_version=(3, 9))
        with tempfile.TemporaryDirectory() as temp:
            allowlist = Path(temp)
            (allowlist / "Cargo.lock").write_text(
                'version = 4\n[[package]]\nname = "foo"\nversion = "1.2.3"\n'
                'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
                'checksum = "abc"\n'
            )
            vendor = allowlist / "vendor"
            crate = vendor / "foo-1.2.3"
            crate.mkdir(parents=True)
            checksum = crate / ".cargo-checksum.json"
            checksum.write_text('{"package":"abc","files":{}}')
            def run():
                return subprocess.run(
                    [sys.executable, str(SCRIPT), str(allowlist)],
                    capture_output=True, text=True, check=False,
                )
            self.assertEqual(run().returncode, 0)
            checksum.write_text('{"package":"wrong"}')
            self.assertIn("dev/scripts/vendor.sh", run().stderr)
            self.assertNotEqual(run().returncode, 0)
            checksum.write_text('{"package":"abc"}')
            (vendor / ".DS_Store").write_text("")
            self.assertNotEqual(run().returncode, 0)
            (vendor / ".DS_Store").unlink()
            crate.rename(vendor / "foo-1.2.2")
            self.assertNotEqual(run().returncode, 0)


if __name__ == "__main__":
    unittest.main()
