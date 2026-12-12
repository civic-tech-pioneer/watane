#!/usr/bin/env python3
"""Fixture checks for the scheduled ignored-test selector (S457)."""

import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from types import SimpleNamespace

spec = importlib.util.spec_from_file_location("slow_tests", Path(__file__).with_name("slow-tests.py"))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class SlowTests(unittest.TestCase):
    def test_regress_s468_skip_excludes_a_test_inside_a_module(self):
        listed = SimpleNamespace(stdout=(
            "reach::slow_case: test\n"
            "reach::other_case: test\n"
            "reach::other_case_two: test\n"
        ))
        with patch.object(module, "skip_names", return_value=(["slow_case"], ["other_case"])), \
             patch.object(module.subprocess, "run", return_value=listed) as listing, \
             patch.object(module.subprocess, "call", return_value=0) as call, \
             patch.object(module.sys, "argv", ["slow-tests.py", "test-loopback"]):
            module.main()
        list_command = listing.call_args.args[0]
        self.assertEqual(list_command[-4:], ["--ignored", "--list", "--format", "terse"])
        args = call.call_args.args[0]
        args = args[args.index("--") + 1:]
        skips = [args[i + 1] for i, a in enumerate(args) if a == "--skip"]
        matches = lambda name, f: name == f if "--exact" in args else f in name
        self.assertTrue(any(matches("reach::other_case", f) for f in skips), args)
        self.assertFalse(any(matches("reach::other_case_two", f) for f in skips), args)

    def test_skip_arguments_match_only_the_named_test(self):
        listed = SimpleNamespace(stdout="reach::other_case: test\n")
        with patch.object(module, "skip_names", return_value=(["slow_case"], ["other_case"])), \
             patch.object(module.subprocess, "run", return_value=listed), \
             patch.object(module.subprocess, "call", return_value=0) as call, \
             patch.object(module.sys, "argv", ["slow-tests.py", "test-loopback"]):
            self.assertEqual(module.main(), 0)
        command = call.call_args.args[0]
        self.assertIn("--exact", command)
        self.assertEqual(command[command.index("--exact") + 1:], ["--skip", "reach::other_case"])

    def test_skip_names_splits_s457_and_rejects_ambiguous_names(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            app = root / "app" / "tests" / "it.rs"
            app.parent.mkdir(parents=True)
            app.write_text('''#[ignore = "slow: S457 full app fixture"]
fn ac1_app() {}
#[ignore = "front: takes the screen"]
fn ac2_front() {}
''')
            host = root / "host" / "tests" / "it.rs"
            host.parent.mkdir(parents=True)
            host.write_text('''#[ignore = "slow: S457 full host fixture"]
fn ac3_host() {}
''')
            dev = root / "dev" / "tests" / "it.rs"
            dev.parent.mkdir(parents=True)
            dev.write_text('''#[cfg_attr(
    windows,
    ignore = "slow: S457 Windows-only fixture"
)]
fn ac4_windows() {}
''')
            self.assertEqual(module.skip_names(root),
                             (["ac1_app", "ac3_host", "ac4_windows"], ["ac2_front"]))
            host.write_text('''#[ignore = "front: takes the screen"]
fn ac1_app() {}
''')
            with self.assertRaisesRegex(ValueError, "ac1_app"):
                module.skip_names(root)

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
#[test]
#[cfg_attr(windows, ignore = "slow: S457 Windows fixture")]
fn ac4_windows() {}
#[cfg_attr(
    windows,
    ignore = "slow: S457 multiline Windows fixture"
)]
fn ac5_windows_multiline() {}
'''
        self.assertEqual(module.ignored_functions(source), [
            ("ac1_builds", "slow: S457 cold build"),
            ("ac2_focus", "front: takes the screen"),
            ("ac3_manual", ""),
            ("ac4_windows", "slow: S457 Windows fixture"),
            ("ac5_windows_multiline", "slow: S457 multiline Windows fixture"),
        ])

    def test_platform_ignore_forms_comments_and_unclosed_attribute(self):
        source = '''#[cfg_attr(unix, ignore = "slow: S457 Unix fixture")] // trailing note
fn unix_reason() {}
#[cfg_attr(
    unix,
    ignore = "front: Unix fixture"
)] // trailing note
fn unix_multiline() {}
#[cfg_attr(unix, ignore)]
fn unix_bare() {}
#[cfg_attr(
    unix,
    ignore
)] // trailing note
fn unix_bare_multiline() {}
#[cfg_attr(unix, allow(dead_code))]
fn not_ignored() {}
#[cfg_attr(unix, ignore = "unfinished"
fn after_unclosed() {}
#[ignore = "slow: S457 after unclosed"] // trailing note
fn after_unclosed_ignore() {}
'''
        self.assertEqual(module.ignored_functions(source), [
            ("unix_reason", "slow: S457 Unix fixture"),
            ("unix_multiline", "front: Unix fixture"),
            ("unix_bare", ""),
            ("unix_bare_multiline", ""),
            ("after_unclosed_ignore", "slow: S457 after unclosed"),
        ])


if __name__ == "__main__":
    unittest.main()
