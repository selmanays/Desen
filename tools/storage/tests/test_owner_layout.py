"""Runtime data stays with its owning source root during verified relocation."""

import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest


TOOLS = Path(__file__).resolve().parents[1]
LAYOUTS = Path(os.environ.get("DESEN_STORAGE_LAYOUT_ROOT", TOOLS))
spec = importlib.util.spec_from_file_location(
    "owner_relocate", Path(os.environ.get("DESEN_RELOCATION_TOOL", TOOLS / "relocate.py")))
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class OwnerLayoutTests(unittest.TestCase):
    def test_legacy_target_layout_uses_separate_owner_roots(self):
        mappings = json.loads((LAYOUTS / "local-layout.json").read_text())
        self.assertEqual({entry["source"]: entry["destination"] for entry in mappings}, {
            "target/app-accounts": "apps/desen-app/storage",
            "target/registry": "services/registry/storage",
            "target/registry-token": "services/registry/.private/registry-token",
            "target/cli-release": "tools/distribution/storage",
        })

    def test_owner_plan_preserves_history_ids_secrets_and_repeat_verification(self):
        mappings = json.loads((LAYOUTS / "owner-layout.json").read_text())
        self.assertEqual({entry["source"]: entry["destination"] for entry in mappings}, {
            "storage/app": "apps/desen-app/storage",
            "storage/registry": "services/registry/storage",
            "storage/private/registry-token": "services/registry/.private/registry-token",
            "storage/private/authoring-cookie.jar": "apps/desen-app/.private/authoring-cookie.jar",
            "storage/distribution": "tools/distribution/storage",
        })
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            project = "accounts/0123456789abcdef0123456789abcdef/projects/abcdef0123456789abcdef0123456789"
            files = {
                f"storage/app/{project}/history/objects/source": bytes(range(256)),
                f"storage/app/{project}/desen.package/page.dsn": b"authored source\n",
                "storage/registry/published/revision": b"immutable publication\n",
                "storage/private/registry-token": b"fake-registry-test-token",
                "storage/private/authoring-cookie.jar": b"fake-app-test-session",
                "storage/distribution/releases/version/manifest.json": b'{"version":"test"}\n',
            }
            for relative, data in files.items():
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
                if relative.startswith("storage/private/"):
                    path.chmod(0o600)
            originals = {entry["source"]: module.fingerprint(root / entry["source"]) for entry in mappings}
            backup, receipt = root / "recovery", root / "receipt.json"
            result = module.relocate(root, mappings, backup, receipt)
            for entry in mappings:
                self.assertEqual(originals[entry["source"]], module.fingerprint(root / entry["destination"]))
                self.assertEqual(originals[entry["source"]], module.fingerprint(backup / entry["source"]))
                self.assertFalse((root / entry["source"]).exists())
            for owner in ("apps/desen-app", "services/registry"):
                for secret in (root / owner / ".private").iterdir():
                    self.assertEqual(secret.stat().st_mode & 0o777, 0o600)
            self.assertEqual(result, module.relocate(root, mappings, backup, receipt))

    def test_overlapping_destination_roots_are_rejected_before_backup(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "old").mkdir()
            (root / "old/store").mkdir()
            (root / "old/store/history").write_bytes(b"history bytes")
            (root / "old/token").write_bytes(b"fake-token")
            mappings = [
                {"source": "old/store", "destination": "apps/editor/storage"},
                {"source": "old/token", "destination": "apps/editor/storage/private/token"},
            ]
            with self.assertRaisesRegex(ValueError, "overlap"):
                module.relocate(root, mappings, root / "recovery", root / "receipt.json")
            self.assertFalse((root / "recovery").exists())
            self.assertEqual((root / "old/store/history").read_bytes(), b"history bytes")


if __name__ == "__main__":
    unittest.main()
