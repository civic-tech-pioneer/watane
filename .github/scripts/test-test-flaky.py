#!/usr/bin/env python3
"""Exercise the CI flake wrapper with a named flake and a Windows abort."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]


class TestFlaky(unittest.TestCase):
    def run_fixture(self, abort):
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
            env = dict(os.environ, PATH=f"{temp}:{os.environ['PATH']}", RUNNER_OS="Windows",
                       GITHUB_OUTPUT=str(output), FAKE_COUNT=str(temp / "count"), GH_TOKEN="")
            result = subprocess.run(
                ["bash", ".github/scripts/test-flaky.sh", "test-loopback"], cwd=ROOT,
                env=env, text=True, capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertTrue((temp / "count").exists(), result.stdout)
            return output.read_text() if output.exists() else ""

    def test_abort_signal_survives_successful_flake_rerun(self):
        self.assertIn("outputless_abort=true", self.run_fixture(abort=True))
        workflow = (ROOT / ".github/workflows/ci.yml").read_text()
        self.assertIn("steps.test.outputs.outputless_abort == 'true'", workflow)

    def test_plain_flake_does_not_request_diagnostic(self):
        self.assertEqual(self.run_fixture(abort=False), "")


if __name__ == "__main__":
    unittest.main()
