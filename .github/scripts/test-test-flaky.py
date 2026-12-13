#!/usr/bin/env python3
"""Exercise the CI flake wrapper with a named flake and a Windows abort."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]


class TestFlaky(unittest.TestCase):
    def run_fixture(self, abort, runner_os="Windows"):
        with tempfile.TemporaryDirectory() as directory:
            temp = Path(directory)
            cargo = temp / "cargo"
            cargo.write_text(
                "#!/bin/bash\n"
                "if [ ! -e \"$FAKE_COUNT\" ]; then\n"
                "  touch \"$FAKE_COUNT\"\n"
                "  echo 'test suite::flaky ... FAILED'\n"
                + ("  echo 'error: process did not exit successfully (exit code: 0xc0000409)'\n" if abort else "")
                + "  exit 1\n"
                "fi\n"
                "echo 'test suite::flaky ... ok'\n"
            )
            cargo.chmod(0o755)
            output = temp / "github-output"
            env = dict(os.environ, PATH=f"{temp}:{os.environ['PATH']}", RUNNER_OS=runner_os,
                       GITHUB_OUTPUT=str(output), FAKE_COUNT=str(temp / "count"))
            for key in ("GITHUB_REF", "GH_TOKEN", "GITHUB_REPOSITORY"):
                env.pop(key, None)
            result = subprocess.run(
                ["bash", ".github/scripts/test-flaky.sh", "test-loopback"], cwd=ROOT,
                env=env, text=True, capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertTrue((temp / "count").exists(), result.stdout)
            return output.read_text() if output.exists() else ""

    def test_fixture_excludes_runner_github_context(self):
        inherited = {"GITHUB_REF": "refs/heads/main", "GH_TOKEN": "runner-token",
                     "GITHUB_REPOSITORY": "owner/repo"}
        with patch.dict(os.environ, inherited), patch.object(subprocess, "run", wraps=subprocess.run) as run:
            self.run_fixture(abort=False)
        child_env = run.call_args.kwargs["env"]
        for key in inherited:
            with self.subTest(key=key):
                self.assertNotIn(key, child_env)

    def test_abort_signal_survives_successful_flake_rerun(self):
        self.assertIn("outputless_abort=true", self.run_fixture(abort=True))
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        self.assertIn("steps.test.outputs.outputless_abort == 'true'", workflow)
        diagnostic = workflow.split("- name: Diagnose Windows app lib abort", 1)[1].split("- name:", 1)[0]
        self.assertIn("!cancelled()", diagnostic)

    def test_windows_diagnostic_condition_is_yaml_scalar(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        diagnostic = workflow.split("- name: Diagnose Windows app lib abort", 1)[1].split("- name:", 1)[0]
        condition = next(line.split("if:", 1)[1].strip() for line in diagnostic.splitlines()
                         if line.strip().startswith("if:"))
        # This assertion works on the CI runner even if PyYAML is absent.
        self.assertTrue(condition.startswith("${{ !cancelled()") and condition.endswith("}}"), condition)
        try:
            import yaml
        except ImportError:
            return
        parsed = yaml.safe_load(workflow)
        steps = (step for job in parsed["jobs"].values() for step in job.get("steps", []))
        parsed_step = next(step for step in steps if step.get("name") == "Diagnose Windows app lib abort")
        self.assertEqual(parsed_step["if"], condition)

    def test_plain_flake_does_not_request_diagnostic(self):
        self.assertEqual(self.run_fixture(abort=False), "")

    def test_abort_text_on_non_windows_does_not_request_diagnostic(self):
        self.assertEqual(self.run_fixture(abort=True, runner_os="Linux"), "")

    def test_ci_lint_runs_this_fixture(self):
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        lint = workflow.split("- name: Test CI cost scripts", 1)[1].split("- name:", 1)[0]
        self.assertIn("python .github/scripts/test-test-flaky.py", lint)


if __name__ == "__main__":
    unittest.main()
