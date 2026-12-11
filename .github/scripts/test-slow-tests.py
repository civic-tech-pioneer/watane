#!/usr/bin/env python3
"""Fixture checks for the scheduled ignored-test selector (S457)."""

import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("slow_tests", Path(__file__).with_name("slow-tests.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class SlowTests(unittest.TestCase):
    def test_selects_slow_and_excludes_front(self):
        source = '''#[test]
#[ignore = "slow: S457 cold build"]
fn ac1_builds() {}
#[test]
#[ignore = "front: takes the screen"]
fn ac2_focus() {}
#[test]
#[ignore]
fn ac3_manual() {}
'''
        self.assertEqual(module.ignored_functions(source), [
            ("ac1_builds", "slow: S457 cold build"),
            ("ac2_focus", "front: takes the screen"),
            ("ac3_manual", ""),
        ])


if __name__ == "__main__":
    unittest.main()
