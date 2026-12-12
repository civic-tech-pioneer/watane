#!/usr/bin/env python3
"""Fixture checks for retained flaky test failure context."""

import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location("flaky_excerpt", Path(__file__).with_name("flaky-excerpt.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class FlakyExcerpt(unittest.TestCase):
    def test_exact_failure_block_is_bounded_and_redacted(self):
        log = """test one::fails ... FAILED
test two::fails ... FAILED
---- one::fails stdout ----
thread 'one' panicked at src/test.rs:42: assertion failed
Authorization: Bearer synthetic-secret
left: `wrong`
---- two::fails stdout ----
right: should never appear
failures:
"""
        result = module.excerpt(log, "one::fails")
        self.assertIn("src/test.rs:42", result)
        self.assertIn("[redacted sensitive line]", result)
        self.assertNotIn("synthetic-secret", result)
        self.assertNotIn("should never appear", result)
        self.assertNotIn("`wrong`", result)
        self.assertEqual(module.excerpt(log, "missing"), "test missing ... FAILED")
        self.assertLessEqual(len(module.excerpt(log + "x" * 10000, "one::fails")), module.MAX_CHARS)


if __name__ == "__main__":
    unittest.main()
