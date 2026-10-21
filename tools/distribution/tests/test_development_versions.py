"""A Desen delivery cannot accidentally become a stable product release."""

import importlib.util
import os
from pathlib import Path
import tempfile
import unittest


SOURCE = Path(os.environ.get("DESEN_RELEASE_GUARD_SOURCE", Path(__file__).resolve().parents[1] / "release.py"))
SPEC = importlib.util.spec_from_file_location("development_release", SOURCE)
RELEASE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RELEASE)


class DevelopmentReleaseTests(unittest.TestCase):
    def test_stable_versions_are_rejected_before_reading_build_inputs(self):
        self.assertEqual(RELEASE.version("1.0.0"), "1.0.0")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for version in ["1.0.0", "1.0.0-beta.1", "2.0.0-dev.1"]:
                with self.subTest(version=version):
                    with self.assertRaisesRegex(ValueError, "development releases must use version 0"):
                        RELEASE.build(root / "missing-binary", root / "missing-web", root / "output", version, "aarch64-apple-darwin")
            self.assertFalse((root / "output").exists())

if __name__ == "__main__":
    unittest.main()
