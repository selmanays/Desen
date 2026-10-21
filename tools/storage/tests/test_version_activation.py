"""Activation refuses changed inputs and restores every tree after a failed swap."""

import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch


TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
SPEC = importlib.util.spec_from_file_location("version_activation", TOOLS / "activate_version_migration.py")
ACTIVATE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ACTIVATE)


class ActivationTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.plan = {"stores": []}
        for index in range(2):
            store = {key: str(self.root / key / str(index)) for key in ["live", "original", "output", "retired"]}
            for key in ["live", "original", "output"]:
                path = Path(store[key])
                path.mkdir(parents=True)
                (path / "source").write_text("development" if key == "output" else "original")
            store["file_sha256"] = ACTIVATE.files(Path(store["live"]))
            store["staged_files"] = ACTIVATE.files(Path(store["output"]))
            self.plan["stores"].append(store)
        self.receipt = self.root / "receipt.json"

    def test_running_service_prevents_any_swap(self):
        def running():
            raise ValueError("service is running")
        with self.assertRaisesRegex(ValueError, "running"):
            ACTIVATE.activate(self.plan, self.receipt, running)
        self.assertEqual((Path(self.plan["stores"][0]["live"]) / "source").read_text(), "original")

    def test_changed_live_or_staged_source_prevents_all_swaps(self):
        for key in ["live", "output"]:
            path = Path(self.plan["stores"][1][key]) / "source"
            before = path.read_text()
            path.write_text("changed")
            with self.assertRaisesRegex(ValueError, "preflight"):
                ACTIVATE.activate(self.plan, self.receipt, lambda: None)
            self.assertEqual((Path(self.plan["stores"][0]["live"]) / "source").read_text(), "original")
            path.write_text(before)

    def test_second_swap_failure_restores_all_originals_and_staged_trees(self):
        failing = Path(self.plan["stores"][1]["output"])
        rename = Path.rename
        def failure(path, target):
            if path == failing:
                raise OSError("injected rename failure")
            return rename(path, target)
        with patch.object(Path, "rename", failure):
            with self.assertRaisesRegex(OSError, "injected"):
                ACTIVATE.activate(self.plan, self.receipt, lambda: None)
        for store in self.plan["stores"]:
            self.assertEqual(ACTIVATE.files(Path(store["live"])), store["file_sha256"])
            self.assertEqual(ACTIVATE.files(Path(store["output"])), store["staged_files"])
            self.assertFalse(Path(store["retired"]).exists())
        self.assertFalse(self.receipt.exists())

    def test_success_keeps_original_live_trees_and_verified_new_sources(self):
        result = ACTIVATE.activate(self.plan, self.receipt, lambda: None)
        self.assertEqual(result["status"], "activated")
        for store in self.plan["stores"]:
            self.assertEqual(ACTIVATE.files(Path(store["live"])), store["staged_files"])
            self.assertEqual(ACTIVATE.files(Path(store["retired"])), store["file_sha256"])
            self.assertFalse(Path(store["output"]).exists())
        self.assertEqual(json.loads(self.receipt.read_text())["stores"], 2)


if __name__ == "__main__":
    unittest.main()
