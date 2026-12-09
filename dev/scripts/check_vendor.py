#!/usr/bin/env python3
"""Check that the ignored allowlist vendor tree matches its lockfile."""

import json
from pathlib import Path
import sys
import tomllib

allowlist = Path(__file__).resolve().parents[1] / "allowlist"
vendor = allowlist / "vendor"
locked = tomllib.loads((allowlist / "Cargo.lock").read_text())
expected = {
    f"{package['name']}-{package['version']}": package['checksum']
    for package in locked['package']
    if package.get('source', '').startswith('registry+')
}
actual = {path.name for path in vendor.iterdir() if path.is_dir()} if vendor.is_dir() else set()
problems = []
for name in sorted(expected.keys() - actual):
    problems.append(f"missing {name}")
for name in sorted(actual - expected.keys()):
    problems.append(f"stale or unexpected {name}")
for name in sorted(expected.keys() & actual):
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
