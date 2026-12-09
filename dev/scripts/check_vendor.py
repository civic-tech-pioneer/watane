#!/usr/bin/env python3
"""Check that the ignored allowlist vendor tree matches its lockfile."""

import json
from pathlib import Path
import re
import sys

def locked_packages(lock):
    """Read the four simple quoted fields used by registry package lock entries."""
    fields = {}
    in_package = False
    for line in lock.splitlines():
        if line.startswith("["):
            if in_package and fields.get("source", "").startswith("registry+"):
                yield fields
            fields = {}
            in_package = line.strip() == "[[package]]"
            continue
        if not in_package:
            continue
        match = re.fullmatch(r'\s*(name|version|source|checksum)\s*=\s*("[^"\\]*")\s*', line)
        if match:
            fields[match.group(1)] = json.loads(match.group(2))
    if in_package and fields.get("source", "").startswith("registry+"):
        yield fields


allowlist = Path(sys.argv[1]) if len(sys.argv) == 2 else Path(__file__).resolve().parents[1] / "allowlist"
vendor = allowlist / "vendor"
expected = {
    f"{package['name']}-{package['version']}": package['checksum']
    for package in locked_packages((allowlist / "Cargo.lock").read_text())
}
actual = {path.name for path in vendor.iterdir()} if vendor.is_dir() else set()
problems = []
for name in sorted(expected.keys() - actual):
    problems.append(f"missing {name}")
for name in sorted(actual - expected.keys()):
    problems.append(f"stale or unexpected {name}")
for name in sorted(expected.keys() & actual):
    if (vendor / name).is_symlink() or not (vendor / name).is_dir():
        problems.append(f"{name}: expected a directory")
        continue
    try:
        checksum = json.loads((vendor / name / '.cargo-checksum.json').read_text())['package']
    except (OSError, ValueError, KeyError) as error:
        problems.append(f"{name}: invalid .cargo-checksum.json ({error})")
        continue
    if checksum != expected[name]:
        problems.append(f"{name}: package checksum differs from Cargo.lock")
if problems:
    print('dev/allowlist/vendor is stale; run dev/scripts/vendor.sh:', file=sys.stderr)
    for problem in problems:
        print(f'  {problem}', file=sys.stderr)
    sys.exit(1)
