#!/usr/bin/env python3
"""Check the feature set used for the released watane-dev binary."""

import json
from pathlib import Path
import subprocess

root = Path(__file__).resolve().parents[2]
metadata = json.loads(
    subprocess.check_output(
        [
            "cargo", "metadata", "--locked", "--format-version", "1",
            "--no-default-features", "--features", "watane-dev/fake-claude",
        ],
        cwd=root,
    )
)
package = next(p for p in metadata["packages"] if p["name"] == "watane-dev")
features = next(
    n["features"] for n in metadata["resolve"]["nodes"] if n["id"] == package["id"]
)
if "fake-host" in features or "fake-claude" not in features:
    raise SystemExit(f"wrong watane-dev release features: {features}")
print(f"watane-dev release features: {features}")
