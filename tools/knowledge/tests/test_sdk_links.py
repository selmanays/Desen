"""SDK links remain checkable in source clones without installed dependencies."""

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest

CHECKER = Path(os.environ.get("DESEN_KNOWLEDGE_CHECKER", Path(__file__).resolve().parents[1] / "check.py"))
spec = importlib.util.spec_from_file_location("knowledge_sdk_check", CHECKER)
knowledge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(knowledge)


class LockedSdkLinks(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        self.owner = self.root / "consumers/independent"
        self.owner.mkdir(parents=True)
        self.document = self.owner / "README.md"
        self.content = b"# Locked language\n\nA source reference.\n"
        self.lock = {"format": 1, "dependency_bundle": ".desen/dependencies/source-example", "files": [
            {"path": "docs/language.md", "bytes": len(self.content),
             "sha256": hashlib.sha256(self.content).hexdigest()}
        ]}
        self.write_lock()

    def write_lock(self):
        (self.owner / "desen-source.lock.json").write_text(json.dumps(self.lock))

    def install(self):
        bundle = self.owner / self.lock["dependency_bundle"]
        target = bundle / "docs/language.md"
        target.parent.mkdir(parents=True)
        target.write_bytes(self.content)
        (self.owner / ".desen/sdk").symlink_to("dependencies/source-example", target_is_directory=True)
        return target

    def test_uninstalled_files_and_directories_use_the_exact_owning_inventory(self):
        self.document.write_text(
            "[Alias](.desen/sdk/docs/language.md)\n"
            "[Directory](.desen/sdk/docs/)\n"
            "[Pinned](.desen/dependencies/source-example/docs/language.md)\n"
            "[Unknown](.desen/sdk/docs/typo.md)\n"
            "[Ordinary missing](missing.md)\n"
        )
        errors, evidence = knowledge.link_errors(self.root)
        self.assertEqual(len(errors), 2, errors)
        self.assertIn("absent from the locked file inventory", errors[0])
        self.assertIn("missing link missing.md", errors[1])
        self.assertEqual(sum("locked SDK inventory:" in item for item in evidence), 3)
        self.assertFalse((self.owner / ".desen").exists())

    def test_uninstalled_fragment_is_explicitly_unverified(self):
        self.document.write_text("[Heading](.desen/sdk/docs/language.md#locked-language)\n")
        errors, evidence = knowledge.link_errors(self.root)
        self.assertEqual(errors, [])
        self.assertEqual(sum("unverified SDK fragment:" in item for item in evidence), 1)

    def test_unsafe_or_malformed_locks_cannot_authorize_an_sdk_link(self):
        self.document.write_text("[Language](.desen/sdk/docs/language.md)\n")
        for mutation in ("traversal", "duplicate", "bad-hash", "bad-json", "missing-lock"):
            with self.subTest(mutation=mutation):
                candidate = json.loads(json.dumps(self.lock))
                if mutation == "traversal":
                    candidate["dependency_bundle"] = ".desen/dependencies/../../outside"
                elif mutation == "duplicate":
                    candidate["files"].append(candidate["files"][0])
                elif mutation == "bad-hash":
                    candidate["files"][0]["sha256"] = "unverified"
                lock_path = self.owner / "desen-source.lock.json"
                lock_path.write_text("{" if mutation == "bad-json" else json.dumps(candidate))
                if mutation == "missing-lock":
                    lock_path.unlink()
                errors, _ = knowledge.link_errors(self.root)
                self.assertEqual(len(errors), 1, errors)
                self.assertIn("invalid SDK lock", errors[0])

    def test_sdk_path_traversal_and_old_bundle_are_not_inventory_matches(self):
        self.document.write_text(
            "[Escaped](.desen/sdk/../../README.md)\n"
            "[Old](.desen/dependencies/source-retired/docs/language.md)\n"
        )
        errors, _ = knowledge.link_errors(self.root)
        self.assertEqual(len(errors), 2, errors)
        self.assertIn("escapes its locked source path", errors[0])
        self.assertIn("does not select the locked dependency bundle", errors[1])

    def test_installed_content_must_match_the_lock_before_heading_checks(self):
        self.document.write_text("[Language](.desen/sdk/docs/language.md#locked-language)\n")
        target = self.install()
        target.write_bytes(self.content + b"Unexpected mutable content.\n")
        errors, _ = knowledge.link_errors(self.root)
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("differs from its locked SHA-256 or byte count", errors[0])
        target.write_bytes(self.content)
        self.assertEqual(knowledge.link_errors(self.root), ([], []))
        self.document.write_text("[Missing heading](.desen/sdk/docs/language.md#typo)\n")
        self.assertIn("missing heading", knowledge.link_errors(self.root)[0][0])
        target.unlink()
        self.assertIn("installed SDK target is missing", knowledge.link_errors(self.root)[0][0])


if __name__ == "__main__":
    unittest.main()
