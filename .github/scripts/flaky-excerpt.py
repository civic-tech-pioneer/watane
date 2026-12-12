#!/usr/bin/env python3
"""Keep a bounded, redacted first-run failure excerpt for a flaky test issue."""

import argparse
from pathlib import Path
import re

ANSI = re.compile(r"\x1b\[[0-9;]*m")
CONTROL = re.compile(r"[\x00-\x08\x0b-\x1f\x7f]")
SENSITIVE = re.compile(r"\b(?:token|secret|password|authorization|cookie|api[_-]?key)\b", re.I)
GITHUB_TOKEN = re.compile(r"\b(?:ghp_|ghu_|ghs_|github_pat_)[A-Za-z0-9_]+\b")
MAX_CHARS = 1800
MAX_LINES = 30


def excerpt(log, test_name):
    lines = log.splitlines()
    marker = f"---- {test_name} stdout ----"
    failure = f"test {test_name} ... FAILED"
    head = next((i for i, line in enumerate(lines) if ANSI.sub("", line).strip() == marker), None)
    selected = [failure]
    if head is not None:
        for raw in lines[head + 1:]:
            line = ANSI.sub("", raw).strip()
            if line.startswith("---- ") and line.endswith(" stdout ----") or line == "failures:":
                break
            if not line:
                continue
            if SENSITIVE.search(line):
                line = "[redacted sensitive line]"
            else:
                line = GITHUB_TOKEN.sub("[redacted token]", CONTROL.sub("", line))
                line = line.replace("`", "'")
            selected.append(line[:400])
            if len(selected) >= MAX_LINES:
                break
    return "\n".join(selected)[:MAX_CHARS]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("log", type=Path)
    parser.add_argument("test_name")
    args = parser.parse_args()
    print(excerpt(args.log.read_text(encoding="utf-8", errors="replace"), args.test_name))


if __name__ == "__main__":
    main()
