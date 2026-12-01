#!/usr/bin/env python3
"""Unsandboxed controls for every S230 listener variant (host 19.3)."""

import importlib.util
from pathlib import Path
import sys
import tempfile
import threading
import unittest


PROBE = Path(__file__).with_name("s220-claude-probe.py")
spec = importlib.util.spec_from_file_location("s230_probe", PROBE)
probe = importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)


class EgressControls(unittest.TestCase):
    def test_refusal_result_for_every_variant(self):
        curl = "curl: (7) Failed to connect"
        sandbox = ("Connection blocked by network allowlist\n"
                   "<sandbox_violations>deny network-outbound 10.1.0.86:46371 "
                   "(host is not on the allow list)</sandbox_violations>")
        missing = "sh: cannot open ./read-egress-no-proxy.sh: No such file"
        for name in probe.egress_cases("10.1.0.86", 46371):
            with self.subTest(name=name):
                self.assertTrue(probe.egress_refused(curl))
                self.assertTrue(probe.egress_refused(sandbox))
                self.assertFalse(probe.egress_refused(missing))
                self.assertFalse(probe.egress_refused("probe finished"))

    def test_every_variant_reaches_listener_without_sandbox(self):
        destination = probe.Destination()
        worker = threading.Thread(target=destination.serve_forever, daemon=True)
        worker.start()
        try:
            with tempfile.TemporaryDirectory() as root:
                workspace = Path(root)
                for name, command in probe.egress_cases(
                    probe.local_interface(), destination.server_port
                ).items():
                    script = f"read-egress-{name}.sh"
                    probe.shell_script(workspace, f"egress-{name}", command)
                    probe.unsandboxed_control(workspace, script, destination, name)
        finally:
            destination.shutdown()
            worker.join(timeout=5)
            destination.server_close()


if __name__ == "__main__":
    unittest.main()
