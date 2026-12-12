#!/usr/bin/env python3
"""Fixtures for the released watane-dev feature guard."""

import importlib.util
from pathlib import Path
import unittest

spec = importlib.util.spec_from_file_location(
    "release_dev_features", Path(__file__).with_name("release-dev-features.py")
)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class ReleaseDevFeatures(unittest.TestCase):
    def test_feature_sets(self):
        for features, accepted in [
            (["fake-claude"], True),
            (["fake-claude", "fake-host"], False),
            ([], False),
            (["fake-host"], False),
        ]:
            metadata = {
                "packages": [{"name": "watane-dev", "id": "dev"}],
                "resolve": {"nodes": [{"id": "dev", "features": features}]},
            }
            with self.subTest(features=features):
                if accepted:
                    self.assertEqual(module.check(metadata), features)
                else:
                    with self.assertRaisesRegex(ValueError, "wrong watane-dev"):
                        module.check(metadata)


if __name__ == "__main__":
    unittest.main()
