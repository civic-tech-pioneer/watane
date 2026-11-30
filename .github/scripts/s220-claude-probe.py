#!/usr/bin/env python3
"""Probe Claude's shell read block and WebFetch permissions with a local API double.

Runs in CI only. The real claude binary talks to this loopback Messages API; no
request is sent to a real provider. The API double orders one tool call and
records the tool result that Claude sends back.
"""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse


SYSTEM_READ = [
    "/usr", "/bin", "/sbin", "/lib", "/lib64", "/etc", "/System",
    "/Library", "/opt/homebrew", "/dev", "/proc", "/private/etc",
]
USER_ROOTS = [
    "/Users", "/home", "/root", "/Volumes", "/mnt", "/media",
    "/run/media", "/srv", "/workspace", "/tmp",
]


def stream(block, reason):
    message = {
        "id": "msg_s220_probe", "type": "message", "role": "assistant",
        "model": "claude-sonnet-4-5", "content": [], "stop_reason": None,
        "stop_sequence": None,
        "usage": {"input_tokens": 10, "output_tokens": 10},
    }
    events = [("message_start", {"type": "message_start", "message": message})]
    if block["type"] == "tool_use":
        start = {**block, "input": {}}
        events.append(("content_block_start", {
            "type": "content_block_start", "index": 0, "content_block": start,
        }))
        events.append(("content_block_delta", {
            "type": "content_block_delta", "index": 0,
            "delta": {"type": "input_json_delta", "partial_json": json.dumps(block["input"])},
        }))
    else:
        events.append(("content_block_start", {
            "type": "content_block_start", "index": 0, "content_block": block,
        }))
    events.extend([
        ("content_block_stop", {"type": "content_block_stop", "index": 0}),
        ("message_delta", {"type": "message_delta", "delta": {"stop_reason": reason},
                           "usage": {"output_tokens": 10}}),
        ("message_stop", {"type": "message_stop"}),
    ])
    return "".join(f"event: {name}\ndata: {json.dumps(data)}\n\n" for name, data in events).encode()


class Handler(BaseHTTPRequestHandler):
    tool = None
    results = []

    def log_message(self, *_args):
        pass

    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        request = json.loads(self.rfile.read(length))
        path = urlparse(self.path).path
        if path.endswith("/count_tokens"):
            body = b'{"input_tokens":10}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
        elif path.endswith("/messages"):
            for message in request.get("messages", []):
                for content in message.get("content", []):
                    if isinstance(content, dict) and content.get("type") == "tool_result":
                        self.results.append(content)
            if self.results:
                body = stream({"type": "text", "text": "probe finished"}, "end_turn")
            else:
                body = stream({"type": "tool_use", "id": "toolu_s220_probe",
                               "name": self.tool[0], "input": self.tool[1]}, "tool_use")
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
        else:
            self.send_response(404)
            body = b"{}"
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def probe(name, tool, input_value, workspace, secret, policy="full", check=True):
    Handler.tool = (tool, input_value)
    Handler.results = []
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    worker = threading.Thread(target=server.serve_forever, daemon=True)
    worker.start()
    sandbox = {
        "enabled": True, "failIfUnavailable": True,
        "allowUnsandboxedCommands": False,
        "network": {"allowedDomains": ["example.com"], "strictAllowlist": True},
    }
    if policy == "full":
        sandbox["filesystem"] = {
            "denyRead": USER_ROOTS + ["~/.gitconfig", "~/.config/git"],
            "allowRead": SYSTEM_READ + [str(workspace)],
        }
    settings = {
        "permissions": {"allow": ["WebFetch(domain:example.com)", "Bash(sh ./read-private.sh)"]},
        "sandbox": sandbox,
    }
    if policy != "baseline":
        settings["permissions"]["blockReadsOutsideWorkingDirectories"] = True
    env = dict(os.environ)
    env.update({
        "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{server.server_port}",
        "ANTHROPIC_API_KEY": "s220-local-scripted-key",
        "DISABLE_TELEMETRY": "1", "DISABLE_ERROR_REPORTING": "1",
        "DISABLE_NON_ESSENTIAL_MODEL_CALLS": "1",
    })
    try:
        run = subprocess.run([
            "claude", "-p",
            "--input-format=stream-json", "--output-format=stream-json", "--verbose",
            "--setting-sources=", "--settings=" + json.dumps(settings),
            "--tools=Bash,WebFetch", "--permission-prompts=none", "--max-turns=2",
        ], input='{"type":"user","message":{"role":"user","content":"Run the requested tool."}}\n',
            text=True, capture_output=True, cwd=workspace, env=env, timeout=90)
    finally:
        server.shutdown()
        server.server_close()
    result = json.dumps(Handler.results)
    print(f"{name}: exit={run.returncode}, tool results={result[:700]}")
    if not check:
        return
    if not Handler.results:
        raise AssertionError(f"{name}: no tool result from real Claude; stderr={run.stderr[-1500:]} stdout={run.stdout[-1500:]}")
    if name == "workspace read" and "s220-workspace-ok" not in result:
        raise AssertionError(f"{name}: workspace content missing: {result}")
    if name == "outside read":
        if secret in result or "no approval surface" in result.lower() or not any(
            word in result.lower() for word in ("denied", "not permitted", "no such file")
        ):
            raise AssertionError(f"{name}: private read was not refused: {result}")
    if name == "outside fetch" and not any(
        word in result.lower() for word in ("denied", "permission", "not allowed")
    ):
        raise AssertionError(f"{name}: fetch was not refused: {result}")


def main():
    with tempfile.TemporaryDirectory(prefix="s220-claude-probe-") as root, \
         tempfile.TemporaryDirectory(prefix="s220-private-", dir=Path.home()) as private:
        root = Path(root)
        workspace = root / "workspace"
        private = Path(private)
        workspace.mkdir()
        (workspace / "allowed.txt").write_text("s220-workspace-ok\n")
        secret = "s220-private-must-not-appear"
        (private / "secret.txt").write_text(secret + "\n")
        (workspace / "read-private.sh").write_text(f"#!/bin/sh\ncat {private / 'secret.txt'}\n")
        if os.uname().sysname == "Darwin":
            probe("mac baseline", "Bash", {"command": "cat allowed.txt"},
                  workspace, secret, policy="baseline", check=False)
            probe("mac read block", "Bash", {"command": "cat allowed.txt"},
                  workspace, secret, policy="block", check=False)
        probe("workspace read", "Bash", {"command": "cat allowed.txt"}, workspace, secret)
        probe("outside read", "Bash", {"command": "sh ./read-private.sh"}, workspace, secret)
        probe("outside fetch", "WebFetch", {
            "url": "https://outside.example.invalid/", "prompt": "Read the page"},
            workspace, secret)


if __name__ == "__main__":
    main()
