"""Build inventories include each consumer's own outputs without traversing SDKs."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


AUDITOR = Path(os.environ.get("DESEN_TARGET_AUDITOR", Path(__file__).resolve().parents[1] / "audit_target.py"))


class TargetInventoryTests(unittest.TestCase):
    def write(self, root, relative, content):
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)

    def audit(self, root):
        result = subprocess.run([sys.executable, "-B", str(AUDITOR), "--root", str(root)], text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        return {row["path"]: row for row in json.loads(result.stdout)["roots"]}

    def test_independent_owner_targets_are_counted_without_scanning_sdk_or_source_targets(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for relative, content in [
                ("target/framework.bin", "framework"),
                ("artifacts/legacy-target/proof.log", "archive"),
                ("apps/editor/Cargo.toml", "owned manifest"),
                ("apps/editor/target/editor.bin", "editor"),
                ("apps/site/desen.package/package.dsn", "owned package"),
                ("apps/site/target/site.wasm", "site"),
                ("apps/trials/tasks/tasks.desen/package.dsn", "owned trial"),
                ("apps/trials/tasks/target/trial.bin", "trial"),
                ("apps/editor/.desen/sdk/target/foreign.bin", "sdk output"),
                ("apps/editor/src/target/source.txt", "source"),
                ("apps/assets/target/unowned.txt", "not a consumer repository"),
            ]:
                self.write(root, relative, content)
            rows = self.audit(root)
            self.assertEqual(set(rows), {
                "target", "artifacts/legacy-target", "apps/editor/target",
                "apps/site/target", "apps/trials/tasks/target",
            })
            for path, expected in [("target", "framework"), ("apps/editor/target", "editor"),
                                   ("apps/site/target", "site"), ("apps/trials/tasks/target", "trial")]:
                self.assertEqual(rows[path]["files"], 1)
                self.assertEqual(rows[path]["logical_bytes"], len(expected))
            self.assertEqual((root / "apps/editor/target/editor.bin").read_text(), "editor")

    def test_symlink_owners_and_output_entries_are_not_followed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "repo"
            root.mkdir()
            external = Path(directory) / "external"
            self.write(external, "Cargo.toml", "foreign manifest")
            self.write(external, "target/foreign.bin", "foreign")
            self.write(root, "apps/ordinary/Cargo.toml", "owned manifest")
            self.write(root, "apps/ordinary/target/current.bin", "current")
            self.write(root, "apps/trials/normal/Cargo.toml", "owned trial")
            self.write(root, "apps/trials/normal/target/current.bin", "current trial")
            (root / "apps/linked").symlink_to(external, target_is_directory=True)
            (root / "apps/trials/linked").symlink_to(external, target_is_directory=True)
            (root / "apps/ordinary/target/foreign").symlink_to(external / "target", target_is_directory=True)
            rows = self.audit(root)
            self.assertNotIn("apps/linked/target", rows)
            self.assertNotIn("apps/trials/linked/target", rows)
            self.assertIn("apps/ordinary/target", rows)
            self.assertEqual(rows["apps/ordinary/target"]["files"], 1)
            self.assertEqual(rows["apps/ordinary/target"]["symlinks"], 1)


if __name__ == "__main__":
    unittest.main()
