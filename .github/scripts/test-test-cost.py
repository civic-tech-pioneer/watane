#!/usr/bin/env python3
"""Fixture checks for the CI test cost sensor (S457)."""

import importlib.util
import json
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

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

    def test_canonical_names_and_no_label_carry_over(self):
        log = """Running tests/it/main.rs (target/debug/build/watane-host/abc/out/it-abc)
test result: ok. 1 passed; finished in 121.00s
Running tests/it/main.rs (target/debug/deps/watane_host-abcdef)
test result: ok. 1 passed; finished in 120.00s
Running tests/other.rs (target/debug/other-abcdef)
test result: ok. 1 passed; finished in 0.01s
"""
        entries = module.rows(log)
        self.assertEqual(entries, [
            ("watane-host / tests/it/main.rs", 121.0),
            ("watane-host / tests/it/main.rs", 120.0),
            ("tests/other.rs", 0.01),
        ])
        self.assertNotIn("abcdef", module.summary(entries, "Linux"))
        self.assertEqual(module.issue_title(entries[0][0], "Linux", "slow"),
                         "test-cost: slow Linux watane-host / tests/it/main.rs")
        self.assertIn("120.00 | OK", module.summary(entries, "Linux", 600, "slow"))
        self.assertIn("601.00 | over 600 s", module.summary([("x", 601)], "Linux", 600, "slow"))

    def test_main_only_reconciles_recovery_and_over_budget(self):
        entries = [("watane-host / tests/it/main.rs", 99.0),
                   ("watane-dev / tests/it/main.rs", 130.0)]
        calls = []
        open_issues = [{"number": 638, "title": "test-cost: Linux watane-host / tests/it/main.rs"}]

        def fake_run(command, **_kwargs):
            calls.append(command)
            if command[:3] == ["gh", "issue", "list"]:
                return SimpleNamespace(returncode=0, stdout=json.dumps(open_issues))
            return SimpleNamespace(returncode=0, stdout="")

        env = {"GH_TOKEN": "test", "GITHUB_REPOSITORY": "owner/repo",
               "GITHUB_REF": "refs/heads/main", "GITHUB_SHA": "abc", "GITHUB_RUN_ID": "42"}
        with patch.dict(module.os.environ, env, clear=True), patch.object(module.subprocess, "run", fake_run):
            self.assertTrue(module.on_main())
            self.assertTrue(module.reconcile(entries, "Linux", 120, "default"))
        self.assertTrue(any(c[:4] == ["gh", "issue", "close", "638"] for c in calls))
        self.assertTrue(any(c[:3] == ["gh", "issue", "create"] for c in calls))
        self.assertTrue(any(c[:4] == ["gh", "issue", "comment", "638"] and
                            "99.00 s" in c[-1] and "abc" in c[-1] for c in calls))
        with patch.dict(module.os.environ, {**env, "GITHUB_REF": "refs/pull/1/merge"}, clear=True):
            self.assertFalse(module.on_main())

    def test_pull_request_main_does_not_call_github(self):
        log = ("Running tests/it/main.rs (target/debug/build/watane-dist/abc/out/it-abc)\n"
               "test result: ok. 1 passed; finished in 130.00s\n")
        env = {"GH_TOKEN": "test", "GITHUB_REPOSITORY": "owner/repo",
               "GITHUB_REF": "refs/pull/1/merge"}
        with patch.dict(module.os.environ, env, clear=True), \
             patch.object(sys, "argv", ["test-cost.py", "test.log"]), \
             patch.object(Path, "read_text", return_value=log), \
             patch.object(module.subprocess, "run", side_effect=AssertionError("gh called on PR")):
            self.assertEqual(module.main(), 0)

    def test_reconcile_uses_worst_time_for_repeated_binary(self):
        name = "watane-dist / tests/it/main.rs"
        calls = []

        def fake_run(command, **_kwargs):
            calls.append(command)
            if command[:3] == ["gh", "issue", "list"]:
                issue = {"number": 651, "title": module.issue_title(name, "Windows", "default")}
                return SimpleNamespace(returncode=0, stdout=json.dumps([issue]))
            return SimpleNamespace(returncode=0, stdout="")

        env = {"GH_TOKEN": "test", "GITHUB_REPOSITORY": "owner/repo",
               "GITHUB_REF": "refs/heads/main", "GITHUB_SHA": "abc", "GITHUB_RUN_ID": "42"}
        with patch.dict(module.os.environ, env, clear=True), patch.object(module.subprocess, "run", fake_run):
            self.assertTrue(module.reconcile([(name, 130.0), (name, 99.0)], "Windows", 120, "default"))
        self.assertTrue(any(c[:4] == ["gh", "issue", "comment", "651"] and "130.00 s" in c[-1]
                            for c in calls))
        self.assertFalse(any(c[:3] == ["gh", "issue", "close"] for c in calls))

    def test_failed_issue_close_fails_reconcile(self):
        name = "watane-dist / tests/it/main.rs"

        def fake_run(command, **_kwargs):
            if command[:3] == ["gh", "issue", "list"]:
                issue = {"number": 651, "title": module.issue_title(name, "Windows", "default")}
                return SimpleNamespace(returncode=0, stdout=json.dumps([issue]))
            if command[:3] == ["gh", "issue", "close"]:
                return SimpleNamespace(returncode=1, stdout="")
            return SimpleNamespace(returncode=0, stdout="")

        env = {"GH_TOKEN": "test", "GITHUB_REPOSITORY": "owner/repo",
               "GITHUB_REF": "refs/heads/main", "GITHUB_SHA": "abc", "GITHUB_RUN_ID": "42"}
        with patch.dict(module.os.environ, env, clear=True), patch.object(module.subprocess, "run", fake_run):
            self.assertFalse(module.reconcile([(name, 99.0)], "Windows", 120, "default"))

    def test_no_completed_binary(self):
        self.assertEqual(module.rows("Compiling watane-app\nerror: build failed"), [])


if __name__ == "__main__":
    unittest.main()
