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
        self.assertIn('-x "${http_proxy:?sandbox proxy missing}" --noproxy \'\'', cases["plain-http"])
        self.assertIn('-x "${https_proxy:?sandbox proxy missing}" --noproxy \'\'', cases["ip-literal"])

    def test_proxy_control_rejects_the_wrong_request_target(self):
        destination = probe.Destination()
        worker = threading.Thread(target=destination.serve_forever, daemon=True)
        worker.start()
        try:
            with tempfile.TemporaryDirectory() as root:
                workspace = Path(root)
                probe.shell_script(workspace, "egress-plain-http",
                                   'curl -sS -m 5 -x "${http_proxy}" --noproxy \'\' http://wrong.invalid/')
                with self.assertRaisesRegex(AssertionError, "wrong target"):
                    probe.unsandboxed_control(workspace, "read-egress-plain-http.sh",
                                              destination, "plain-http")
        finally:
            destination.shutdown()
            worker.join(timeout=5)
            destination.server_close()

    def test_proxy_control_rejects_an_extra_request_target(self):
        destination = probe.Destination()
        worker = threading.Thread(target=destination.serve_forever, daemon=True)
        worker.start()
        try:
            with tempfile.TemporaryDirectory() as root:
                workspace = Path(root)
                address = probe.local_interface()
                expected = f"http://{address}:{destination.server_port}/"
                probe.shell_script(workspace, "egress-plain-http",
                                   f'curl -sS -m 5 -x "${{http_proxy}}" --noproxy \'\' {expected}; '
                                   f'curl -sS -m 5 -x "${{http_proxy}}" --noproxy \'\' http://extra.invalid/')
                with self.assertRaisesRegex(AssertionError, "wrong target"):
                    probe.unsandboxed_control(workspace, "read-egress-plain-http.sh",
                                              destination, "plain-http")
                self.assertIn(expected, destination.targets)
        finally:
            destination.shutdown()
            worker.join(timeout=5)
            destination.server_close()

    def test_destination_does_no_name_lookup(self):
        def refuse(*_):
            raise AssertionError("socket.getfqdn called")

        original = socket.getfqdn
        socket.getfqdn = refuse
        try:
            destination = probe.Destination()
        finally:
            socket.getfqdn = original
        try:
            self.assertGreater(destination.server_port, 0)
        finally:
            destination.server_close()

    def test_proxy_control_rejects_wrong_connect_authority(self):
        destination = probe.Destination()
        worker = threading.Thread(target=destination.serve_forever, daemon=True)
        worker.start()
        try:
            with tempfile.TemporaryDirectory() as root:
                workspace = Path(root)
                probe.shell_script(workspace, "egress-ip-literal",
                                   'curl -ksS -m 5 -x "${https_proxy}" --noproxy \'\' https://wrong.invalid/')
                with self.assertRaisesRegex(AssertionError, "wrong target"):
                    probe.unsandboxed_control(workspace, "read-egress-ip-literal.sh",
                                              destination, "ip-literal")
        finally:
            destination.shutdown()
            worker.join(timeout=5)
            destination.server_close()

    def test_regress_s242_silent_connection_is_closed_within_a_second(self):
        destination = probe.Destination()
        worker = threading.Thread(target=destination.serve_forever, daemon=True)
        worker.start()
        try:
            with socket.create_connection((probe.local_interface(), destination.server_port), timeout=2) as connection:
                connection.settimeout(2)
                self.assertEqual(connection.recv(1), b"")
        finally:
            destination.shutdown()
            worker.join(timeout=5)
            destination.server_close()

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

    def test_late_arrival_fails_its_own_case(self):
        original_control, original_probe = probe.unsandboxed_control, probe.probe
        address, port, late = probe.local_interface(), [None], []

        def control(workspace, script, destination, name):
            port[0] = destination.server_port
            original_control(workspace, script, destination, name)

        def late_probe(name, *_):
            if name == "egress no-proxy":
                def connect():
                    time.sleep(0.3)
                    socket.create_connection((address, port[0]), timeout=2).close()
                worker = threading.Thread(target=connect)
                worker.start()
                late.append(worker)
            return "Exit code 7\ncurl: (7) Couldn't connect to server"

        probe.unsandboxed_control, probe.probe = control, late_probe
        try:
            with tempfile.TemporaryDirectory() as root:
                with self.assertRaisesRegex(AssertionError, "^egress no-proxy: sandbox reached"):
                    probe.egress_probes(Path(root), "secret", {})
        finally:
            probe.unsandboxed_control, probe.probe = original_control, original_probe
            for worker in late:
                worker.join(timeout=3)

    def test_prior_arrival_during_last_case_fails_after_all_cases(self):
        original_control, original_probe, original_cases = (
            probe.unsandboxed_control, probe.probe, probe.egress_cases)
        address = probe.local_interface()
        first_port = [None]

        def cases(addr, port):
            all_cases = original_cases(addr, port)
            return {name: all_cases[name] for name in ("no-proxy", "socks")}

        def control(workspace, script, destination, name):
            if name == "no-proxy":
                first_port[0] = destination.server_port
            original_control(workspace, script, destination, name)

        def fake_probe(name, *_):
            if name == "egress socks":
                with socket.create_connection((address, first_port[0]), timeout=2):
                    pass
            return "Exit code 7\ncurl: (7) Couldn't connect to server"

        probe.unsandboxed_control, probe.probe, probe.egress_cases = control, fake_probe, cases
        try:
            with tempfile.TemporaryDirectory() as root:
                with self.assertRaisesRegex(AssertionError, "egress no-proxy: sandbox reached"):
                    probe.egress_probes(Path(root), "secret", {})
        finally:
            probe.unsandboxed_control, probe.probe, probe.egress_cases = (
                original_control, original_probe, original_cases)

    def test_arrival_during_next_control_is_not_absorbed(self):
        original_control, original_probe = probe.unsandboxed_control, probe.probe
        address = probe.local_interface()
        port, calls = [None], [0]
        go, landed = threading.Event(), threading.Event()
        late = []

        def connect():
            go.wait(10)
            with socket.create_connection((address, port[0]), timeout=2):
                pass
            time.sleep(0.2)
            landed.set()

        def fake_probe(_name, *_):
            calls[0] += 1
            if calls[0] == 1:
                worker = threading.Thread(target=connect)
                worker.start()
                late.append(worker)
            return "Exit code 7\ncurl: (7) Couldn't connect to server"

        def control(workspace, script, destination, name):
            if calls[0] == 0:
                port[0] = destination.server_port
            if calls[0] == 1:
                go.set()
                self.assertTrue(landed.wait(5))
            original_control(workspace, script, destination, name)

        probe.unsandboxed_control, probe.probe = control, fake_probe
        try:
            with tempfile.TemporaryDirectory() as root:
                with self.assertRaisesRegex(AssertionError, "egress no-proxy: sandbox reached"):
                    probe.egress_probes(Path(root), "secret", {})
            self.assertEqual(calls[0], 1, "caught only after later cases ran")
        finally:
            probe.unsandboxed_control, probe.probe = original_control, original_probe
            go.set()
            for worker in late:
                worker.join(timeout=5)

    def test_late_arrival_cannot_replace_failed_control(self):
        original_probe, original_cases = probe.probe, probe.egress_cases
        address, calls, late, holder = probe.local_interface(), [0], [], {}

        def fake_probe(_name, *_):
            calls[0] += 1
            if calls[0] == 1:
                def connect():
                    time.sleep(2.3)
                    with socket.create_connection((address, holder["port"]), timeout=2):
                        pass
                worker = threading.Thread(target=connect)
                worker.start()
                late.append(worker)
            return "Exit code 7\ncurl: (7) Couldn't connect to server"

        def cases(addr, port):
            if port:
                holder.setdefault("port", port)
            commands = original_cases(addr, port)
            commands["socks"] = "sleep 0.5; curl -sS -m 1 http://127.0.0.1:1/"
            return commands

        probe.probe, probe.egress_cases = fake_probe, cases
        try:
            with tempfile.TemporaryDirectory() as root:
                with self.assertRaisesRegex(AssertionError, "egress (no-proxy: sandbox reached|socks: unsandboxed control)"):
                    probe.egress_probes(Path(root), "secret", {})
        finally:
            probe.probe, probe.egress_cases = original_probe, original_cases
            for worker in late:
                worker.join(timeout=5)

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
