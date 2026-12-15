#!/usr/bin/env python3
"""Run the slow tests moved by S457, excluding the existing long slow layer."""

import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
IGNORE = re.compile(r'^\s*#\[ignore(?:\s*=\s*"([^"]*)")?\]\s*(?://.*)?$')
PLATFORM_IGNORE = re.compile(r'^\s*#\[cfg_attr\(.*?,\s*ignore(?:\s*=\s*"([^"]*)")?\s*\)\]\s*(?://.*)?$')
ATTRIBUTE_END = re.compile(r'\)\]\s*(?://.*)?$')
FUNCTION = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)\s*\(')


def ignored_functions(source):
    pending = None
    found = []
    platform_attribute = None
    for line in source.splitlines():
        stripped = line.strip()
        # A malformed multiline attribute must not consume later functions or attributes.
        if platform_attribute is not None and (FUNCTION.match(line) or stripped.startswith("#[")):
            platform_attribute = None
        if platform_attribute is not None:
            platform_attribute += " " + stripped
            if not ATTRIBUTE_END.search(stripped):
                continue
            ignore = PLATFORM_IGNORE.match(platform_attribute)
            platform_attribute = None
        elif stripped.startswith("#[cfg_attr("):
            if not ATTRIBUTE_END.search(stripped):
                platform_attribute = stripped
                continue
            ignore = PLATFORM_IGNORE.match(stripped)
        else:
            ignore = IGNORE.match(line)
        if ignore:
            pending = ignore.group(1) or ""
        function = FUNCTION.match(line)
        if function and pending is not None:
            found.append((function.group(1), pending))
            pending = None
    return found


def skip_names(root):
    reasons = {}
    for crate in ("app", "host", "dev", "dist", "install", "log", "net", "node", "pkg"):
        for directory in (root / crate / "src", root / crate / "tests"):
            if not directory.exists():
                continue
            for path in directory.rglob("*.rs"):
                for name, reason in ignored_functions(path.read_text(encoding="utf-8")):
                    reasons.setdefault(name, set()).add(reason.startswith("slow: S457 "))
    ambiguous = [name for name, kinds in reasons.items() if len(kinds) > 1]
    if ambiguous:
        raise ValueError(f"S457 and other ignored tests share function names: {ambiguous}")
    slow = sorted(name for name, kinds in reasons.items() if True in kinds)
    skipped = sorted(name for name, kinds in reasons.items() if True not in kinds)
    return slow, skipped


def main():
    if len(sys.argv) != 2:
        raise SystemExit("usage: slow-tests.py <cargo features>")
    slow, skipped = skip_names(ROOT)
    if not slow:
        raise SystemExit("no #[ignore = \"slow: S457 ...\"] tests found")
    print(f"Running S457 ignored slow tests ({len(slow)} function names); excluding {len(skipped)} other ignored tests", flush=True)
    base = ["cargo", "test", "--workspace", "--locked", "--no-fail-fast", "--features", sys.argv[1], "--"]
    # libtest's --exact compares --skip with the full module path, not the
    # source function name. Ask the binaries for their actual ignored paths.
    listing = subprocess.run(base + ["--ignored", "--list", "--format", "terse"],
                             cwd=ROOT, env=os.environ.copy(), text=True,
                             stdout=subprocess.PIPE, check=True)
    skipped_names = set(skipped)
    paths = sorted({line[:-6] for line in listing.stdout.splitlines()
                    if line.endswith(": test") and line[:-6].rsplit("::", 1)[-1] in skipped_names})
    command = base + ["--ignored", "--exact"]
    for path in paths:
        command.extend(("--skip", path))
    return subprocess.call(command, cwd=ROOT, env=os.environ.copy())


if __name__ == "__main__":
    raise SystemExit(main())
