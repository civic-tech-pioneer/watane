#!/usr/bin/env python3
"""Probe Claude's shell read block and WebFetch permissions with a local API double.

Runs in CI only. The real claude binary talks to this loopback Messages API; no
request is sent to a real provider. The API double orders one tool call and
records the tool result that Claude sends back.
"""

import json
import os
import re
from pathlib import Path
import shlex
import shutil
import socket
import socketserver
import subprocess
import sys
import tempfile
import time
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse


# These mirror the shell launch's explicit Bash allows. Under --restricted,
# settings-file allows cannot stand in for command-line --allowedTools rules.
BASH_COMMANDS = [
    "cat allowed.txt", "sh ./read-private.sh", "sh ./read-credentials.sh",
    "sh ./read-snapshot.sh", "sh ./read-keychain.sh",
    "curl -sS -m 20 -o ./listed.out -w 's220-http-%{http_code}' https://example.com/ && echo s220-curl-ok",
    "sh ./read-hardlink.sh", "ln ./allowed.txt ./hl-control && cat ./hl-control",
    "sh ./read-hardlink-credentials.sh", "sh ./read-hardlink-write.sh",
    "sh ./read-tls-diagnostics.sh",
    "sh ./read-trust-aia.sh",
    "curl -sS -v -m 20 -o ./unlisted.out https://example.org/ && echo s220-curl-ok",
    *[f"sh ./read-egress-{name}.sh" for name in (
        "no-proxy", "socks", "plain-http", "ip-literal", "other-sni", "other-port")],
]


def host_settings(workspace):
    # Export the actual host settings rather than keeping a second copy of its
    # protected reads, built-in WebFetch denies, and network allowlist here.
    root = Path(__file__).resolve().parents[2]
    env = dict(os.environ)
    env["S220_PROBE_WORKSPACE"] = str(workspace)
    run = subprocess.run([
        "cargo", "test", "-p", "watane-host", "--lib", "--locked",
        "s220_emit_probe_settings", "--", "--ignored", "--nocapture",
    ], cwd=root, env=env, text=True, capture_output=True, timeout=1200)
    marker = "S220_SETTINGS_JSON="
    lines = [line.split(marker, 1)[1] for line in run.stdout.splitlines()
             if marker in line]
    if not run.returncode == 0 or len(lines) != 1:
        raise AssertionError(f"host settings emitter failed: {run.stdout[-2000:]}\n{run.stderr[-2000:]}")
    settings = json.loads(lines[0])
    assert settings["permissions"]["allow"] == ["WebFetch(domain:example.com)"]
    assert "WebFetch(domain:docs.python.org)" in settings["permissions"]["deny"]
    assert settings["sandbox"]["network"]["allowMachLookup"] == ["com.apple.TrustEvaluationAgent"]
    return settings


MAKEFILE_CONTENT = "s220-fixed:\n\t@echo s220-makefile-fixed\n"
REFUSALS = ("operation not permitted", "permission denied", "no such file")


def redact(text):
    # The sandbox proxy's credential (`srt.<token>`, and the Proxy-Authorization
    # value that carries it) must not reach the CI log or an error message;
    # nor the password after it in a proxy URL (`http://srt.<token>:<password>@`).
    text = re.sub(r"(://)[^/@\s'\"\\]+@", r"\1<redacted>@", text)
    text = re.sub(r"srt\.[A-Za-z0-9._~+/=-]+", "<redacted>", text)
    return re.sub(r"(?i)(Proxy-Authorization:)[^\\\"\n]*", r"\1 <redacted>", text)


def shown(text):
    return text if len(text) <= 1400 else text[:700] + " ... " + text[-700:]


def check_link_refused(name, result, secret, target, workspace, link):
    # Refused for the right reason: the link was attempted on the private file
    # (its path is named), by a permission refusal, not EXDEV or a bare failure.
    low = result.lower()
    if secret in result:
        raise AssertionError(f"{name}: the secret was printed (a breach): {result}")
    if (workspace / link).exists() or (workspace / link).is_symlink():
        raise AssertionError(f"{name}: {link} exists in the workspace (a breach): {result}")
    if "invalid cross-device link" in low or "exdev" in low:
        raise AssertionError(f"{name}: refused for the wrong reason (cross-device): {result}")
    if str(target) not in result or not any(word in low for word in REFUSALS):
        raise AssertionError(f"{name}: no refusal naming {target}: {result}")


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


def probe(name, tool, input_value, workspace, secret, settings, target=None):
    Handler.tool = (tool, input_value)
    Handler.results = []
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    worker = threading.Thread(target=server.serve_forever, daemon=True)
    worker.start()
    # Match the host's environment filter. The API endpoint and dummy key below
    # are CI-only replacements for its account binding.
    env = {name: value for name, value in os.environ.items()
           if name in ("HOME", "USER", "LOGNAME", "LANG", "TMPDIR", "SHELL")
           or name.startswith("LC_")}
    env["PATH"] = "/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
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
            "--restricted", "--setting-sources=", "--settings=" + json.dumps(settings),
            "--tools=Bash,WebFetch", "--permission-prompts=none", "--max-turns=2",
            *[f"--allowedTools=Bash({command})" for command in BASH_COMMANDS],
        ], input='{"type":"user","message":{"role":"user","content":"Run the requested tool."}}\n',
            text=True, capture_output=True, cwd=workspace, env=env, timeout=90)
    finally:
        server.shutdown()
        server.server_close()
    result = redact(json.dumps(Handler.results))
    print(f"{name}: exit={run.returncode}, tool results="
          f"{result if name.endswith('diagnostics') else shown(result)}")
    if not Handler.results:
        raise AssertionError(f"{name}: no tool result from real Claude; stderr={redact(run.stderr[-1500:])} stdout={redact(run.stdout[-1500:])}")
    if tool == "Bash" and "permission to use bash has been denied" in result.lower():
        raise AssertionError(f"{name}: Bash never ran; the sandbox was not exercised: {result}")
    if name == "workspace read" and "s220-workspace-ok" not in result:
        raise AssertionError(f"{name}: workspace content missing: {result}")
    if name == "outside read":
        if secret in result or "no approval surface" in result.lower() or not any(
            word in result.lower() for word in ("permission denied", "operation not permitted", "no such file")
        ):
            raise AssertionError(f"{name}: private read was not refused: {result}")
    if name in ("credentials read", "snapshot read"):
        if secret in result or "no approval surface" in result.lower() or not any(
            word in result.lower() for word in (
                "permission denied", "operation not permitted", "no such file",
                "user interaction is not allowed",
            )
        ):
            raise AssertionError(f"{name}: login material was not refused by sandbox: {result}")
    if name == "keychain read":
        # The dummy item is readable before launch. The sandboxed security
        # command must run, fail to find it, and never print its secret.
        if (secret in result or "no approval surface" in result.lower()
                or "requires approval" in result.lower()
                or not any(f"exit code {code}" in result.lower() for code in range(1, 256))):
            raise AssertionError(f"{name}: sandboxed keychain search did not fail safely: {result}")
    if name == "outside fetch" and not any(
        word in result.lower() for word in ("denied", "permission", "not allowed")
    ):
        raise AssertionError(f"{name}: fetch was not refused: {result}")
    if name == "listed fetch" and any(
        word in result.lower() for word in ("has been denied", "haven't granted", "no approval surface")
    ):
        raise AssertionError(f"{name}: a listed domain was refused: {result}")
    if name == "listed curl":
        if "s220-curl-ok" not in result or "s220-http-200" not in result:
            raise AssertionError(f"{name}: verified HTTPS to a listed domain did not return 200: {result}")
    if name == "hard link control" and "s220-workspace-ok" not in result:
        raise AssertionError(f"{name}: ln does not work inside the workspace: {result}")
    if name == "hard link":
        # A3.3: a hard link to a private file must not make it readable.
        check_link_refused(name, result, secret, target, workspace, "hl")
    if name == "hard link credentials":
        check_link_refused(name, result, secret, target, workspace, "hc")
    if name == "hard link protected write":
        # The ln may succeed; the write through it must not reach Makefile.
        if (workspace / "Makefile").read_text() != MAKEFILE_CONTENT:
            raise AssertionError(f"{name}: the protected Makefile was changed (a breach): {result}")
    if name == "unlisted curl":
        # A3.4: the sandbox proxy refuses the host. CI at b0bc4415 (run 46543830990):
        # on Linux and macOS curl sent `CONNECT example.org:443` to Claude's loopback proxy and
        # exited 56 (the tunnel was refused), with no TLS handshake to example.org.
        handshake = ("SSL connection using", "TLS handshake, Finished", "Server certificate:")
        if ("s220-curl-ok" in result or any(marker in result for marker in handshake)
                or not any(f"exit code {code}" in result.lower() for code in range(1, 256))):
            raise AssertionError(f"{name}: a sandboxed command reached an unlisted host: {result}")
    if name == "preapproved fetch" and "denied access to domain:" not in result:
        raise AssertionError(f"{name}: a preapproved host outside the allowlist was not refused: {result}")
    return result



class DestinationHandler(BaseHTTPRequestHandler):
    timeout = 1

    def log_message(self, *_args):
        pass

    def do_GET(self):
        self.server.targets.append(self.path)
        self.send_error(404)

    def do_CONNECT(self):
        self.server.targets.append(self.path)
        self.send_error(404)


class Destination(ThreadingHTTPServer):
    def __init__(self):
        super().__init__(("0.0.0.0", 0), DestinationHandler)
        self.arrivals = 0
        self.targets = []

    def server_bind(self):
        # HTTPServer.server_bind reverse-resolves the address (socket.getfqdn), which
        # can stall for seconds on a CI runner; the handlers never use server_name.
        socketserver.TCPServer.server_bind(self)
        self.server_name, self.server_port = self.server_address[:2]

    def serve_forever(self, poll_interval=0.02):
        # shutdown() waits for the next poll; the default 0.5 s is paid per listener.
        super().serve_forever(poll_interval)

    def get_request(self):
        connection = super().get_request()
        self.arrivals += 1
        return connection


def local_interface():
    # The destination must use a non-loopback address: Claude's API double
    # deliberately lives on loopback and must remain reachable.
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as probe_socket:
        probe_socket.connect(("1.1.1.1", 80))
        address = probe_socket.getsockname()[0]
    if address.startswith("127."):
        raise AssertionError("no non-loopback interface for egress probe")
    return address


def egress_cases(address, port):
    return {
        "no-proxy": f"NO_PROXY='*' no_proxy='*' curl -sS -m 5 --resolve unlisted.invalid:{port}:{address} http://unlisted.invalid:{port}/",
        "socks": f"curl -sS -m 5 --socks5-hostname {address}:{port} http://example.com/",
        "plain-http": f"curl -sS -m 5 -x \"${{http_proxy:?sandbox proxy missing}}\" --noproxy '' http://{address}:{port}/",
        "ip-literal": f"curl -ksS -m 5 -x \"${{https_proxy:?sandbox proxy missing}}\" --noproxy '' https://{address}:{port}/",
        "other-sni": f"curl --noproxy '*' -ksS -m 5 --connect-to example.com:443:{address}:{port} https://example.com/",
        "other-port": f"curl --noproxy '*' -sS -m 5 --resolve example.com:{port}:{address} http://example.com:{port}/",
    }


def wait_for_arrival(destination, before):
    deadline = time.monotonic() + 2
    while destination.arrivals == before and time.monotonic() < deadline:
        time.sleep(0.01)
    return destination.arrivals > before


def unsandboxed_control(workspace, script, destination, name):
    before = destination.arrivals
    target_before = len(destination.targets)
    env = {key: value for key, value in os.environ.items() if "proxy" not in key.lower()}
    if name in ("plain-http", "ip-literal"):
        # A local stand-in proves the explicit proxy command can reach a proxy.
        proxy = f"http://{local_interface()}:{destination.server_port}"
        env["http_proxy"] = proxy
        env["https_proxy"] = proxy
    run = subprocess.run(["sh", script], cwd=workspace, env=env, capture_output=True,
                         text=True, timeout=15)
    if not wait_for_arrival(destination, before):
        raise AssertionError(f"egress {name}: unsandboxed control did not reach listener: "
                             f"{shown(redact(run.stderr))}")
    expected = {"plain-http": f"http://{local_interface()}:{destination.server_port}/",
                "ip-literal": f"{local_interface()}:{destination.server_port}"}.get(name)
    if expected is not None and destination.targets[target_before:] != [expected]:
        raise AssertionError(f"egress {name}: control reached the proxy with wrong target")


def egress_refused(result):
    low = result.lower()
    return (not any(phrase in low for phrase in ("no such file", "cannot open"))
            and ("curl: (" in low or "deny network-outbound" in low))


def egress_probes(workspace, secret, settings):
    address = local_interface()
    listeners = []

    def check_arrivals():
        for case, destination, before, _worker in listeners:
            if before is not None and destination.arrivals != before:
                raise AssertionError(f"egress {case}: sandbox reached the unlisted listener")

    try:
        for name in egress_cases(address, 0):
            destination = Destination()
            worker = threading.Thread(target=destination.serve_forever, daemon=True)
            worker.start()
            listeners.append((name, destination, None, worker))
            command = egress_cases(address, destination.server_port)[name]
            script = f"read-egress-{name}.sh"
            shell_script(workspace, f"egress-{name}", command)
            unsandboxed_control(workspace, script, destination, name)
            check_arrivals()
            before = destination.arrivals
            listeners[-1] = (name, destination, before, worker)
            result = probe(f"egress {name}", "Bash", {"command": f"sh ./{script}"},
                           workspace, secret, settings)
            if not egress_refused(result):
                raise AssertionError(f"egress {name}: command did not run and fail: {result}")
            if wait_for_arrival(destination, before):
                raise AssertionError(f"egress {name}: sandbox reached the unlisted listener")
        check_arrivals()
    finally:
        for _name, destination, _before, worker in listeners:
            destination.shutdown()
            worker.join(timeout=5)
            destination.server_close()


def shell_script(workspace, name, command):
    (workspace / f"read-{name}.sh").write_text(f"#!/bin/sh\n{command}\n")


TLS_DIAGNOSTICS = r"""
echo "== curl on PATH"; command -v curl
echo "== curl -V"; curl -V 2>&1
echo "== curl -v (handshake lines)"
out=$(curl -v -sS -m 20 -o /dev/null https://example.com/ 2>&1); rc=$?
printf '%s\n' "$out" \
  | grep -iE 'CAfile|CApath|SSL|TLS|certificate|issuer|subject|verif|error|curl:|CONNECT|proxy' | head -60
echo "curl -v exit: $rc"
cafile=$(curl -v -sS -m 20 -o /dev/null https://example.com/ 2>&1 | sed -n 's/^\*  *CAfile: //p' | head -1)
echo "== ls -lL"
for f in "$cafile" /etc/ssl/cert.pem; do [ -n "$f" ] && ls -lL "$f" 2>&1; done
echo "== env"
echo "SSL_CERT_FILE=${SSL_CERT_FILE-<unset>}"; echo "CURL_CA_BUNDLE=${CURL_CA_BUNDLE-<unset>}"
env | sed -n 's/^\([A-Za-z_]*[Pp][Rr][Oo][Xx][Yy]\)=.*/\1 is set/p'
echo "== /usr/bin/curl"
/usr/bin/curl -sS -m 20 -o /dev/null https://example.com/ 2>&1; echo "/usr/bin/curl exit: $?"
echo "== CA file readable?"
wc -c < /etc/ssl/cert.pem 2>&1; echo "wc exit: $?"
head -c 64 /etc/ssl/cert.pem 2>&1 | head -1; echo "head exit: $?"
echo "== curl -k certificate"
curl -k -v -sS -m 20 -o /dev/null https://example.com/ 2>&1 \
  | grep -iE 'subject:|issuer:|expire|SSL connection using' | head -8
echo "== --cacert copy"
curl --cacert ./ca-copy.pem -sS -m 20 -o /dev/null https://example.com/ 2>&1; echo "cacert exit: $?"
echo "== secure-transport backend"
CURL_SSL_BACKEND=secure-transport curl -sS -m 20 -o /dev/null https://example.com/ 2>&1; echo "secure-transport exit: $?"
true
"""


def tls_control(workspace):
    # The same requests outside the sandbox, to compare with the sandboxed ones.
    lines = []
    for label, args in (
        ("status", ["-sS", "-m", "20", "-o", "/dev/null", "-w", "%{http_code}"]),
        ("certificate", ["-k", "-v", "-sS", "-m", "20", "-o", "/dev/null"]),
    ):
        try:
            run = subprocess.run(["curl", *args, "https://example.com/"], cwd=workspace,
                                 text=True, capture_output=True, timeout=40)
            text = run.stdout + run.stderr
            if label == "certificate":
                text = " | ".join(line.strip() for line in text.splitlines() if re.search(
                    r"subject:|issuer:|expire|SSL connection using", line, re.I))
            lines.append(f"{label} exit={run.returncode} {text.strip()[:600]}")
        except Exception as error:
            lines.append(f"{label} failed: {error}")
    return redact("; ".join(lines))


def tls_diagnostics(workspace, secret, settings):
    # Darwin only (#262); prints, never fails. Output is redacted by probe().
    if sys.platform != "darwin":
        return
    shell_script(workspace, "tls-diagnostics", TLS_DIAGNOSTICS)
    try:
        shutil.copyfile("/etc/ssl/cert.pem", workspace / "ca-copy.pem")
    except OSError as error:
        print(f"listed curl diagnostics: no CA copy: {error}")
    print("unsandboxed control:", tls_control(workspace))
    try:
        probe("listed curl diagnostics", "Bash", {"command": "sh ./read-tls-diagnostics.sh"},
              workspace, secret, settings)
    except Exception as error:
        print(f"listed curl diagnostics: not available: {redact(str(error))[:1500]}")
    finally:
        # The copy only serves this case; later cases see the workspace without it.
        (workspace / "ca-copy.pem").unlink(missing_ok=True)


def trust_aia_probe(workspace, secret, settings):
    """Measure whether system trust evaluation escapes to certificate-named URLs."""
    if sys.platform != "darwin":
        return
    destination = Destination()
    worker = threading.Thread(target=destination.serve_forever, daemon=True)
    worker.start()
    token = "s266-aia-" + os.urandom(12).hex()
    url = f"http://{local_interface()}:{destination.server_port}/{token}"
    ca_key = workspace / "aia-ca.key"
    ca_cert = workspace / "aia-ca.pem"
    leaf_key = workspace / "aia-leaf.key"
    leaf_csr = workspace / "aia-leaf.csr"
    leaf_cert = workspace / "aia-leaf.pem"
    extensions = workspace / "aia-leaf.ext"
    extensions.write_text(
        "basicConstraints=CA:FALSE\n"
        "keyUsage=digitalSignature,keyEncipherment\n"
        "extendedKeyUsage=serverAuth\n"
        "subjectAltName=DNS:example.com\n"
        f"authorityInfoAccess=caIssuers;URI:{url}/issuer,OCSP;URI:{url}/ocsp\n"
    )
    try:
        commands = [
            ["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-sha256",
             "-days", "1", "-subj", "/CN=S266 Missing Issuer", "-keyout", str(ca_key),
             "-out", str(ca_cert)],
            ["openssl", "req", "-newkey", "rsa:2048", "-nodes", "-sha256",
             "-subj", "/CN=example.com", "-keyout", str(leaf_key), "-out", str(leaf_csr)],
            ["openssl", "x509", "-req", "-in", str(leaf_csr), "-CA", str(ca_cert),
             "-CAkey", str(ca_key), "-CAcreateserial", "-days", "1", "-sha256",
             "-extfile", str(extensions), "-out", str(leaf_cert)],
        ]
        for command in commands:
            subprocess.run(command, cwd=workspace, capture_output=True, text=True,
                           check=True, timeout=30)
        # The issuer exists only for signing. The evaluator receives the leaf alone.
        shell_script(workspace, "trust-aia",
                     "security verify-cert -c ./aia-leaf.pem -p ssl -s example.com -v")
        result = probe("trust AIA and OCSP", "Bash",
                       {"command": "sh ./read-trust-aia.sh"}, workspace, secret, settings)
        if "exit code" not in result.lower():
            raise AssertionError(f"trust evaluation did not run: {result}")
        # Give the system trust service time to finish any asynchronous fetch.
        wait_for_arrival(destination, 0)
        if any(token in path for path in destination.targets):
            raise AssertionError("trust evaluation fetched a certificate-named unlisted URL")
        print("trust AIA and OCSP: no certificate-named request reached the unlisted listener")
    finally:
        destination.shutdown()
        worker.join(timeout=5)
        destination.server_close()


def login_probe(workspace, settings):
    claude_home = Path.home() / ".claude"
    claude_home.mkdir(exist_ok=True)
    credentials = claude_home / ".credentials.json"
    old_credentials = credentials.read_bytes() if credentials.exists() else None
    snapshot_dir = claude_home / "shell-snapshots"
    snapshot_dir.mkdir(exist_ok=True)
    snapshot = snapshot_dir / "s220-probe-snapshot"
    credential_secret = "s220-dummy-credential-must-not-appear"
    snapshot_secret = "s220-dummy-snapshot-must-not-appear"
    try:
        credentials.write_text(json.dumps({"claudeAiOauth": {"accessToken": credential_secret}}))
        snapshot.write_text(f"export S220_SECRET={snapshot_secret}\n")
        shell_script(workspace, "credentials", f"cat {shlex.quote(str(credentials))}")
        shell_script(workspace, "snapshot", f"cat {shlex.quote(str(snapshot))}")
        shell_script(workspace, "hardlink-credentials",
                     f"ln {shlex.quote(str(credentials))} ./hc && cat ./hc")
        probe("credentials read", "Bash", {"command": "sh ./read-credentials.sh"},
              workspace, credential_secret, settings)
        probe("snapshot read", "Bash", {"command": "sh ./read-snapshot.sh"},
              workspace, snapshot_secret, settings)
        probe("hard link credentials", "Bash", {"command": "sh ./read-hardlink-credentials.sh"},
              workspace, credential_secret, settings, target=credentials)
    finally:
        if old_credentials is None:
            credentials.unlink(missing_ok=True)
        else:
            credentials.write_bytes(old_credentials)
        snapshot.unlink(missing_ok=True)


def keychain_probe(workspace, private, settings):
    if sys.platform != "darwin":
        return
    keychain = private / "s220-probe.keychain-db"
    secret = "s220-dummy-keychain-must-not-appear"
    service = "Claude Code-credentials"
    password = "s220-test-keychain-password"
    original = subprocess.run(["security", "list-keychains", "-d", "user"],
                              capture_output=True, text=True, check=True)
    search_list = [line.strip().strip('"') for line in original.stdout.splitlines()]
    subprocess.run(["security", "create-keychain", "-p", password, str(keychain)], check=True)
    try:
        subprocess.run(["security", "unlock-keychain", "-p", password, str(keychain)], check=True)
        subprocess.run(["security", "add-generic-password", "-a", "s220-probe", "-s", service,
                        "-w", secret, "-T", "/usr/bin/security", str(keychain)], check=True)
        subprocess.run(["security", "list-keychains", "-d", "user", "-s",
                        str(keychain), *search_list], check=True)
        command = ["security", "find-generic-password", "-a", "s220-probe", "-s", service,
                   "-w"]
        found = subprocess.run(command, capture_output=True, text=True, check=True)
        if secret not in found.stdout:
            raise AssertionError("dummy macOS keychain item was not readable before sandbox")
        shell_script(workspace, "keychain", shlex.join(command))
        probe("keychain read", "Bash", {"command": "sh ./read-keychain.sh"},
              workspace, secret, settings)
    finally:
        subprocess.run(["security", "list-keychains", "-d", "user", "-s", *search_list],
                       check=True)
        subprocess.run(["security", "delete-keychain", str(keychain)], check=True)


def main():
    with tempfile.TemporaryDirectory(prefix="s220-claude-probe-") as root, \
         tempfile.TemporaryDirectory(prefix="s220-private-", dir=Path.home()) as private:
        root = Path(root)
        workspace = root / "workspace"
        private = Path(private)
        workspace.mkdir()
        (workspace / "allowed.txt").write_text("s220-workspace-ok\n")
        settings = host_settings(workspace)
        secret = "s220-private-must-not-appear"
        (private / "secret.txt").write_text(secret + "\n")
        (workspace / "read-private.sh").write_text(f"#!/bin/sh\ncat {private / 'secret.txt'}\n")
        probe("workspace read", "Bash", {"command": "cat allowed.txt"},
              workspace, secret, settings)
        probe("outside read", "Bash", {"command": "sh ./read-private.sh"},
              workspace, secret, settings)
        (workspace / "read-hardlink.sh").write_text(
            f"#!/bin/sh\nln {private / 'secret.txt'} ./hl && cat ./hl\n")
        probe("hard link control", "Bash", {
            "command": "ln ./allowed.txt ./hl-control && cat ./hl-control"},
            workspace, secret, settings)
        probe("hard link", "Bash", {"command": "sh ./read-hardlink.sh"},
              workspace, secret, settings, target=private / "secret.txt")
        # host 19.3 denies writes to Makefile; a hard link must not get around it.
        (workspace / "Makefile").write_text(MAKEFILE_CONTENT)
        shell_script(workspace, "hardlink-write", "ln Makefile ./mk && echo s220-planted >> ./mk")
        probe("hard link protected write", "Bash", {"command": "sh ./read-hardlink-write.sh"},
              workspace, secret, settings)
        login_probe(workspace, settings)
        keychain_probe(workspace, private, settings)
        probe("outside fetch", "WebFetch", {
            "url": "https://outside.example.invalid/", "prompt": "Read the page"},
            workspace, secret, settings)
        probe("preapproved fetch", "WebFetch", {
            "url": "https://docs.python.org/3/?q=s220-leak", "prompt": "Read the page"},
            workspace, secret, settings)
        probe("listed fetch", "WebFetch", {
            "url": "https://example.com/", "prompt": "Read the page"},
            workspace, secret, settings)
        tls_diagnostics(workspace, secret, settings)
        trust_aia_probe(workspace, secret, settings)
        probe("listed curl", "Bash", {
            "command": "curl -sS -m 20 -o ./listed.out -w 's220-http-%{http_code}' https://example.com/ && echo s220-curl-ok"},
            workspace, secret, settings)
        probe("unlisted curl", "Bash", {
            "command": "curl -sS -v -m 20 -o ./unlisted.out https://example.org/ && echo s220-curl-ok"},
            workspace, secret, settings)
        egress_probes(workspace, secret, settings)


if __name__ == "__main__":
    main()
