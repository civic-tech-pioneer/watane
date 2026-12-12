#!/usr/bin/env python3
"""Summarize libtest binary times and reconcile CI test-cost issues (S457/S459)."""

import argparse
import json
import os
import re
from pathlib import Path
import subprocess

ANSI = re.compile(r"\x1b\[[0-9;]*m")
RUNNING = re.compile(r"^\s*Running (.+)$")
FINISHED = re.compile(r"^test result: (?:ok|FAILED)\..*finished in ([0-9.]+)s\s*$")
DOC = re.compile(r"^\s*Doc-tests (.+)$")
UNIT_CRATE = re.compile(r"(?:^|/)deps/(watane_\w+)-[0-9a-f]+(?:\.exe)?$")
BUILD_CRATE = re.compile(r"(?:^|/)build/(watane-[^/]+)/")


def rows(output):
    current = None
    seconds = None
    found = []
    for raw in output.splitlines():
        line = ANSI.sub("", raw)
        running = RUNNING.match(line)
        doc = DOC.match(line)
        if running:
            if current and seconds is not None:
                found.append((current, seconds))
            seconds = None
            command = running.group(1).strip()
            # The parenthesized executable is diagnostic data. Its build hash is not a
            # binary identity and must not enter the summary or the issue title.
            description, _, executable = command.partition(" (")
            path = executable.removesuffix(")").replace("\\", "/")
            binary = BUILD_CRATE.search(path) or UNIT_CRATE.search(path)
            crate = binary.group(1).replace("_", "-") if binary else None
            current = f"{crate} / {description}" if crate else description
        elif doc:
            if current and seconds is not None:
                found.append((current, seconds))
            seconds = None
            current = "Doc-tests " + doc.group(1).strip()
        else:
            finished = FINISHED.match(line)
            if finished and current:
                # A child can print its own result before the parent binary ends.
                seconds = float(finished.group(1))
    if current and seconds is not None:
        found.append((current, seconds))
    return found


def issue_key(name):
    return name.replace("\\", "/")


def issue_title(name, system, suite):
    scope = "slow " if suite == "slow" else ""
    return f"test-cost: {scope}{system} {issue_key(name)}"


def on_main():
    return os.environ.get("GITHUB_REF") == "refs/heads/main"


def reconcile(entries, system, limit, suite):
    """Update open issues for over-budget and recovered binaries on main."""
    if not os.environ.get("GH_TOKEN") or not os.environ.get("GITHUB_REPOSITORY"):
        return False
    listed = subprocess.run(
        ["gh", "issue", "list", "--label", "test-cost", "--state", "open", "--limit", "200", "--json", "number,title"],
        text=True, capture_output=True,
    )
    if listed.returncode:
        return False
    open_issues = {issue["title"]: issue["number"] for issue in json.loads(listed.stdout)}
    run_url = (f"{os.environ.get('GITHUB_SERVER_URL', 'https://github.com')}/"
               f"{os.environ['GITHUB_REPOSITORY']}/actions/runs/{os.environ.get('GITHUB_RUN_ID', '?')}")
    ok = True
    worst = {}
    for name, seconds in entries:
        worst[name] = max(seconds, worst.get(name, 0))
    for name, seconds in worst.items():
        title = issue_title(name, system, suite)
        number = open_issues.get(title)
        if seconds > limit:
            body = (f"`{name}` took {seconds:.2f} s on {system} ({limit:g} s budget): {run_url}"
                    f"\n\nCommit: `{os.environ.get('GITHUB_SHA', '?')}`. Refs S457.")
            if number:
                command = ["gh", "issue", "comment", str(number), "--body", body]
            else:
                for label, color in (("test-cost", "D93F0B"), ("upkeep", "0E8A16")):
                    subprocess.run(["gh", "label", "create", label, "--color", color], capture_output=True)
                command = ["gh", "issue", "create", "--title", title,
                           "--label", "test-cost", "--label", "upkeep", "--body", body]
            ok = subprocess.run(command, capture_output=True).returncode == 0 and ok
        elif number:
            body = (f"`{name}` is back under the {limit:g} s budget: {seconds:.2f} s on {system}. "
                    f"Measured on `{os.environ.get('GITHUB_SHA', '?')}`: {run_url}")
            commented = subprocess.run(
                ["gh", "issue", "comment", str(number), "--body", body], capture_output=True
            ).returncode == 0
            closed = commented and subprocess.run(
                ["gh", "issue", "close", str(number)], capture_output=True
            ).returncode == 0
            ok = closed and ok
    return ok


def summary(entries, system, limit=120.0, suite="default"):
    lines = [f"### {suite.title()} test binary time: {system}", "", "| OS | Binary | Seconds | Budget |", "|---|---|---:|---|" ]
    for name, seconds in entries:
        safe_name = name.replace("|", "\\|").replace("`", "'")
        state = f"over {limit:g} s" if seconds > limit else "OK"
        lines.append(f"| {system} | `{safe_name}` | {seconds:.2f} | {state} |")
    if not entries:
        lines.append(f"| {system} | No completed test binary in log | — | — |")
    return "\n".join(lines) + "\n\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("log", type=Path)
    parser.add_argument("--os", default=os.environ.get("RUNNER_OS", "local"))
    parser.add_argument("--summary", type=Path, default=os.environ.get("GITHUB_STEP_SUMMARY"))
    parser.add_argument("--limit", type=float, default=120.0)
    parser.add_argument("--suite", choices=("default", "slow"), default="default")
    args = parser.parse_args()
    entries = rows(args.log.read_text(encoding="utf-8", errors="replace"))
    report = summary(entries, args.os, args.limit, args.suite)
    if args.summary:
        with args.summary.open("a", encoding="utf-8") as output:
            output.write(report)
    else:
        print(report, end="")
    if on_main() and not reconcile(entries, args.os, args.limit, args.suite):
        print("::error::could not reconcile test-cost issues")
        return 1
    for name, seconds in entries:
        if seconds > args.limit:
            print(f"::warning::test binary {name} took {seconds:.2f} s on {args.os} ({args.limit:g} s budget)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
