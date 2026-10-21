"""Offline migration must preserve durable data and refuse running writers."""

import importlib.util
import json
from pathlib import Path
import socket
import tempfile
import unittest
from unittest.mock import patch

spec = importlib.util.spec_from_file_location("relocate", Path(__file__).parents[1] / "relocate.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class RelocationTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        (self.root / "old/project/history").mkdir(parents=True)
        (self.root / "old/project/history/object").write_bytes(bytes(range(256)))
        (self.root / "old/credential").write_bytes(b"private-test-value")
        self.mapping = [{"source": "old/project", "destination": "storage/project"},
                        {"source": "old/credential", "destination": "storage/private/credential"}]
        self.backup = self.root / "recovery"
        self.receipt = self.root / "receipt.json"

    def test_full_tree_and_private_file_survive_with_repeatable_receipt(self):
        before = module.fingerprint(self.root / "old/project")
        receipt = module.relocate(self.root, self.mapping, self.backup, self.receipt)
        self.assertEqual(before, module.fingerprint(self.root / "storage/project"))
        self.assertEqual(before, module.fingerprint(self.backup / "old/project"))
        self.assertFalse((self.root / "old/project").exists())
        self.assertEqual(receipt, module.relocate(self.root, self.mapping, self.backup, self.receipt))
        self.assertEqual(b"private-test-value", (self.root / "storage/private/credential").read_bytes())

    def test_existing_destination_is_never_overwritten(self):
        destination = self.root / "storage/project"
        destination.mkdir(parents=True)
        (destination / "existing").write_text("keep")
        with self.assertRaises(ValueError):
            module.relocate(self.root, self.mapping, self.backup, self.receipt)
        self.assertEqual("keep", (destination / "existing").read_text())
        self.assertTrue((self.root / "old/project/history/object").is_file())

    def test_later_move_failure_restores_all_earlier_locations(self):
        rename = Path.rename
        def failing(source, target):
            if source == (self.root / "old/credential").resolve():
                raise OSError("test interruption")
            return rename(source, target)
        with patch.object(Path, "rename", failing):
            with self.assertRaises(OSError):
                module.relocate(self.root, self.mapping, self.backup, self.receipt)
        self.assertTrue((self.root / "old/project/history/object").is_file())
        self.assertTrue((self.root / "old/credential").is_file())
        self.assertFalse(self.receipt.exists())

    def test_running_service_is_rejected_before_any_mutation(self):
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            port = listener.getsockname()[1]
            with self.assertRaisesRegex(ValueError, "stop the configured service"):
                module.assert_stopped({"port": port, "processes": []})
        self.assertTrue((self.root / "old/project/history/object").is_file())
        self.assertFalse(self.backup.exists())


if __name__ == "__main__":
    unittest.main()
