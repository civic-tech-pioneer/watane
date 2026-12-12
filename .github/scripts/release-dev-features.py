#!/usr/bin/env python3
"""Check the feature set used for the released watane-dev binary."""

import json
from pathlib import Path
import subprocess

def check(metadata):
    package = next(p for p in metadata["packages"] if p["name"] == "watane-dev")
    features = next(
        n["features"] for n in metadata["resolve"]["nodes"] if n["id"] == package["id"]
    )
    if "fake-host" in features or "fake-claude" not in features:
        raise ValueError(f"wrong watane-dev release features: {features}")
    return features


def main():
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
    print(f"watane-dev release features: {check(metadata)}")


if __name__ == "__main__":
    main()
