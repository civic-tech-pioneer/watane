#!/usr/bin/env python3
"""Unsandboxed controls for every S230 listener variant (host 19.3)."""

import importlib.util
from pathlib import Path
import socket
import sys
import tempfile
import threading
import time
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
                self.assertFalse(probe.egress_refused("Permission to use Bash has been denied"))

    def test_http_and_ip_literal_choose_proxy(self):
        cases = probe.egress_cases("10.1.0.86", 46371)
        self.assertIn('-x "$http_proxy" --noproxy \'\'', cases["plain-http"])
        self.assertIn('-x "$https_proxy" --noproxy \'\'', cases["ip-literal"])

    def test_late_sandboxed_arrival_fails_probe(self):
        original_control, original_probe = probe.unsandboxed_control, probe.probe
        address = probe.local_interface()
        late_threads = []

        def late_probe(_name, _tool, _value, _workspace, _secret, _settings):
            # The connection arrives after the tool result, while the listener lives.
            def connect():
                time.sleep(0.3)
                with socket.create_connection((address, destination_port[0]), timeout=2):
                    pass
            worker = threading.Thread(target=connect)
            worker.start()
            late_threads.append(worker)
            return "Exit code 7\ncurl: (7) Couldn't connect to server"

        destination_port = [None]

        def control(workspace, script, destination, name):
            destination_port[0] = destination.server_port
            original_control(workspace, script, destination, name)

        probe.unsandboxed_control, probe.probe = control, late_probe
        try:
            with tempfile.TemporaryDirectory() as root:
                with self.assertRaisesRegex(AssertionError, "sandbox reached"):
                    probe.egress_probes(Path(root), "secret", {})
        finally:
            probe.unsandboxed_control, probe.probe = original_control, original_probe
            for worker in late_threads:
                worker.join(timeout=3)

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
