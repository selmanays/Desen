"""Runtime stores must not become documentation or link-check inputs."""

import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "knowledge_storage_check", Path(__file__).resolve().parents[1] / "check.py"
)
knowledge = importlib.util.module_from_spec(spec)
spec.loader.exec_module(knowledge)


class StorageBoundaries(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name).resolve()
        for relative, scope in knowledge.VAULTS.items():
            self.write(f"{relative}/README.md", scope=scope)

    def write(self, relative, scope=None):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        prefix = f"---\ntype: guide\nstatus: current\nscope: {scope}\n---\n\n" if scope else ""
        path.write_text(prefix + "# Example\n\nA document for this source owner.\n")
        return path

    def test_private_runtime_documents_are_not_scanned_or_vault_members(self):
        private = [
            "storage/docs/legacy.md",
            "artifacts/docs/proof.md",
            "apps/desen-app/storage/projects/example/docs/private.md",
            "apps/desen-app/artifacts/docs/private.md",
            "apps/desen-app/.local/registry/docs/private.md",
            "services/registry/storage/docs/private.md",
            "tools/distribution/storage/docs/private.md",
            "apps/trials/example/storage/project/docs/private.md",
            "apps/trials/example/artifacts/docs/private.md",
        ]
        for relative in private:
            self.write(relative).write_text("[Unpublished private draft](missing-private-file.md)\n")
        self.assertEqual(knowledge.link_errors(self.root)[0], [])
        self.assertEqual(knowledge.metadata_errors(self.root), [])
        scanned = {path.relative_to(self.root).as_posix() for path in knowledge.markdown_files(self.root)}
        self.assertFalse(scanned.intersection(private))

    def test_authored_storage_topics_are_still_checked(self):
        retained = {
            "tools/storage/README.md": None,
            "apps/desen-app/docs/storage/README.md": "desen-app",
            "apps/trials/example/docs/storage/README.md": "trials",
            "services/registry/src/storage/README.md": None,
        }
        for relative, scope in retained.items():
            self.write(relative, scope)
        scanned = {path.relative_to(self.root).as_posix() for path in knowledge.markdown_files(self.root)}
        self.assertTrue(set(retained).issubset(scanned))
        vaults = {path.relative_to(self.root).as_posix(): scope
                  for path, scope in knowledge.vault_documents(self.root)}
        self.assertEqual(vaults["apps/desen-app/docs/storage/README.md"], "desen-app")
        self.assertEqual(vaults["apps/trials/example/docs/storage/README.md"], "trials")
        self.assertNotIn("tools/storage/README.md", vaults)
        self.assertEqual(knowledge.metadata_errors(self.root), [])
        document = self.root / "apps/desen-app/docs/storage/README.md"
        with document.open("a") as output:
            output.write("\n[Missing source](missing.md)\n")
        errors, _ = knowledge.link_errors(self.root)
        self.assertEqual(len(errors), 1)
        self.assertIn("missing link missing.md", errors[0])

    def test_runtime_owner_case_aliases_are_not_scanned(self):
        candidates = ["STORAGE/project/private.md", "ARTIFACTS/private.md",
                      "apps/desen-app/STORAGE/project/private.md", "services/registry/STORAGE/private.md",
                      "tools/distribution/STORAGE/private.md", "apps/trials/example/ARTIFACTS/private.md"]
        private, distinct = set(), set()
        for relative in candidates:
            path = self.write(relative)
            owner = path.parent
            while owner.name not in {"STORAGE", "ARTIFACTS"}:
                owner = owner.parent
            canonical = owner.with_name(owner.name.lower())
            if canonical.exists() and canonical.samefile(owner):
                private.add(relative)
                path.write_text("[Literal private fixture](missing-private-fixture.md)\n")
            else:
                distinct.add(relative)
        scanned = {path.relative_to(self.root).as_posix() for path in knowledge.markdown_files(self.root)}
        self.assertFalse(scanned.intersection(private))
        self.assertTrue(distinct.issubset(scanned))
        self.assertEqual(knowledge.link_errors(self.root)[0], [])

    def test_case_aliases_of_owner_components_keep_runtime_classification(self):
        for actual, alias in [
            ("apps/desen-app/storage/private.md", "APPS/DESEN-APP/STORAGE/private.md"),
            ("services/registry/storage/private.md", "SERVICES/REGISTRY/STORAGE/private.md"),
            ("tools/distribution/storage/private.md", "TOOLS/DISTRIBUTION/STORAGE/private.md"),
            ("apps/trials/example/storage/private.md", "APPS/TRIALS/EXAMPLE/STORAGE/private.md"),
        ]:
            with self.subTest(owner=actual):
                path = self.write(actual)
                alternate = self.root / alias
                if alternate.exists() and alternate.samefile(path):
                    self.assertTrue(knowledge.runtime_path(self.root, alternate))
                else:
                    separate = self.write(alias)
                    self.assertFalse(knowledge.runtime_path(self.root, separate))


if __name__ == "__main__":
    unittest.main()
