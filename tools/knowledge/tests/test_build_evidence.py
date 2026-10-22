"""Unavailable owner-local build proofs are evidence, not missing source links."""

import importlib.util
import os
from pathlib import Path
import tempfile
import unittest

CHECKER = Path(os.environ.get("DESEN_KNOWLEDGE_CHECKER", Path(__file__).resolve().parents[1] / "check.py"))
spec = importlib.util.spec_from_file_location("knowledge_build_evidence", CHECKER)
knowledge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(knowledge)


class OwnerBuildEvidence(unittest.TestCase):
    def test_only_an_owners_direct_runtime_areas_are_local_evidence(self):
        for name in ("apps/independent", "apps/trials/proof-design", "services/shared", "tools/distribution"):
            with self.subTest(owner=name), tempfile.TemporaryDirectory() as directory:
                root = Path(directory).resolve()
                owner = root / name
                docs = owner / "docs"
                docs.mkdir(parents=True)
                (docs / "README.md").write_text(
                    "[Build proof](../target/proof/manifest.json)\n"
                    "[Local proof](../.local/proof/result.json)\n"
                    "[Private recovery](../.private/recovery/manifest.json)\n"
                    "[Source topic](target/missing.md)\n"
                    "[Nested source topic](../src/target/missing.md)\n"
                    "[Nested storage topic](../src/storage/missing.md)\n"
                )
                errors, evidence = knowledge.link_errors(root)
                self.assertEqual(len(errors), 3, errors)
                self.assertTrue(all("missing link" in item for item in errors), errors)
                self.assertEqual(evidence, [
                    f"{name}/docs/README.md: unavailable local evidence ../.local/proof/result.json",
                    f"{name}/docs/README.md: unavailable local evidence ../.private/recovery/manifest.json",
                    f"{name}/docs/README.md: unavailable local evidence ../target/proof/manifest.json",
                ])
                self.assertFalse((owner / "target").exists())
                self.assertFalse((owner / "Cargo.toml").exists())


if __name__ == "__main__":
    unittest.main()
