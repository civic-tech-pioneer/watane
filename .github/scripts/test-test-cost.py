#!/usr/bin/env python3
"""Fixture checks for the CI test cost sensor (S457)."""

import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("test_cost", Path(__file__).with_name("test-cost.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class TestCost(unittest.TestCase):
    def test_regress_s457_nested_child_result_line(self):
        log = """     Running tests/it/main.rs (target/debug/build/watane-pkg/3593/out/it-3593)
running 241 tests
running 1 test
test unpack_umask::ac5_unpack_modes_ignore_umask ... ok
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 240 filtered out; finished in 0.00s
test unpack_umask::ac5_unpack_modes_ignore_umask ... ok
test result: ok. 239 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 130.39s
"""
        self.assertEqual([s for _, s in module.rows(log)], [130.39])

    def test_multiple_binaries_and_ansi(self):
        log = """Running unittests src/lib.rs (target/debug/deps/watane_host-123)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 119.99s
     Running tests/it/main.rs (target/debug/build/watane-app/3455abc/out/it-456)
\x1b[32mtest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 120.01s\x1b[0m
   Doc-tests watane_host
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
"""
        entries = module.rows(log)
        self.assertEqual([seconds for _, seconds in entries], [119.99, 120.01, 0.02])
        self.assertIn("watane-app / tests/it/main.rs", entries[1][0])
        self.assertEqual(module.issue_key(entries[1][0]), "watane-app / tests/it/main.rs")
        report = module.summary(entries, "macOS")
        self.assertIn("| macOS |", report)
        self.assertIn("120.01 | over 120 s", report)
        self.assertIn("119.99 | OK", report)

    def test_no_completed_binary(self):
        self.assertEqual(module.rows("Compiling watane-app\nerror: build failed"), [])


if __name__ == "__main__":
    unittest.main()
