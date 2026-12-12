#!/usr/bin/env python3
"""Summarize libtest binary times and enforce the default-suite budget (S457)."""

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
UNIT_CRATE = re.compile(r"(?:^|/)\b(watane_\w+)-[0-9a-f]+(?:\.exe)?\)?$")
BUILD_CRATE = re.compile(r"(?:^|/)build/(watane-[^/]+)/")


def rows(output):
    current = None
    crate = None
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
            current = running.group(1).strip()
            path = current.replace("\\", "/")
            binary = BUILD_CRATE.search(path) or UNIT_CRATE.search(path)
            if binary:
                crate = binary.group(1)
            if crate:
                current = f"{crate} / {current}"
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
    # Keep a stable title across rebuilds, whose executable hash changes.
    return re.sub(r"\s+\([^)]*\)$", "", name.replace("\\", "/"))


def report_over_budget(name, seconds, system):
    """File or update a test-cost issue; fail the step if that is unavailable."""
    if not os.environ.get("GH_TOKEN") or not os.environ.get("GITHUB_REPOSITORY"):
        return False
    title = f"test-cost: {system} {issue_key(name)}"
    run_url = f"{os.environ.get('GITHUB_SERVER_URL', 'https://github.com')}/{os.environ['GITHUB_REPOSITORY']}/actions/runs/{os.environ.get('GITHUB_RUN_ID', '?')}"
    body = f"`{name}` took {seconds:.2f} s on {system} (120 s budget): {run_url}\n\nRefs S457."
    listed = subprocess.run(
        ["gh", "issue", "list", "--label", "test-cost", "--state", "open", "--limit", "200", "--json", "number,title"],
        text=True, capture_output=True,
    )
    if listed.returncode:
        return False
    matching = [issue["number"] for issue in json.loads(listed.stdout) if issue["title"] == title]
    if matching:
        command = ["gh", "issue", "comment", str(matching[0]), "--body", body]
    else:
        for label, color in (("test-cost", "D93F0B"), ("upkeep", "0E8A16")):
            subprocess.run(["gh", "label", "create", label, "--color", color], capture_output=True)
        command = ["gh", "issue", "create", "--title", title, "--label", "test-cost", "--label", "upkeep", "--body", body]
    return subprocess.run(command, capture_output=True).returncode == 0


def summary(entries, system, limit=120.0):
    lines = [f"### Test binary time: {system}", "", "| OS | Binary | Seconds | Budget |", "|---|---|---:|---|" ]
    for name, seconds in entries:
        safe_name = name.replace("|", "\\|").replace("`", "'")
        state = "over 120 s" if seconds > limit else "OK"
        lines.append(f"| {system} | `{safe_name}` | {seconds:.2f} | {state} |")
    if not entries:
        lines.append(f"| {system} | No completed test binary in log | — | — |")
    return "\n".join(lines) + "\n\n"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("log", type=Path)
    parser.add_argument("--os", default=os.environ.get("RUNNER_OS", "local"))
    parser.add_argument("--summary", type=Path, default=os.environ.get("GITHUB_STEP_SUMMARY"))
    args = parser.parse_args()
    entries = rows(args.log.read_text(encoding="utf-8", errors="replace"))
    report = summary(entries, args.os)
    if args.summary:
        with args.summary.open("a", encoding="utf-8") as output:
            output.write(report)
    else:
        print(report, end="")
    unreconciled = False
    for name, seconds in entries:
        if seconds > 120:
            if report_over_budget(name, seconds, args.os):
                print(f"::warning::test binary {name} took {seconds:.2f} s on {args.os}; test-cost issue updated")
            else:
                print(f"::error::test binary {name} took {seconds:.2f} s on {args.os}; could not file test-cost issue")
                unreconciled = True
    return int(unreconciled)


if __name__ == "__main__":
    raise SystemExit(main())
