"""Only an independently confirmed empty native bookmark response is writable."""

import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


SCRIPT = Path(os.environ.get("DESEN_OBSIDIAN_SCRIPT", Path(__file__).resolve().parents[1] / "obsidian.py"))
SPEC = importlib.util.spec_from_file_location("obsidian_bookmarks_subject", SCRIPT)
OBSIDIAN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OBSIDIAN)


class EmptyBookmarksTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name).resolve()
        self.vaults = {name: self.directory / name for name in ["core", "app"]}
        for path in self.vaults.values():
            path.mkdir()
            (path / "README.md").write_text("# Vault knowledge\n")
        self.config = self.directory / "obsidian.json"
        self.config.write_text(json.dumps({"vaults": {name + "-id": {"path": str(path)} for name, path in self.vaults.items()}}))
        self.bookmarks = []
        self.empty_response = "No bookmarks found.\n"
        self.empty_stderr = ""
        self.count_response = "0\n"
        self.count_stderr = ""
        self.count_code = 0
        self.count_queries = 0

    def run_command(self, arguments, **kwargs):
        command = arguments[2:]
        if command == ["vault", "info=path"]:
            output = str(self.vaults["core"])
        elif command == ["bookmarks", "verbose", "format=json"]:
            return subprocess.CompletedProcess(arguments, 0, json.dumps(self.bookmarks) if self.bookmarks else self.empty_response,
                                               self.empty_stderr)
        elif command == ["bookmarks", "total"]:
            self.count_queries += 1
            if self.count_code and kwargs.get("check"):
                raise subprocess.CalledProcessError(self.count_code, arguments, self.count_response, self.count_stderr)
            return subprocess.CompletedProcess(arguments, self.count_code, self.count_response, self.count_stderr)
        elif command[0] == "bookmark":
            values = dict(argument.split("=", 1) for argument in command[1:])
            self.bookmarks.append({"type": "url", "value": values["url"], "title": values["title"]})
            output = ""
        else:
            self.fail(f"unexpected fixture CLI command: {command}")
        return subprocess.CompletedProcess(arguments, 0, output, "")

    def navigate(self):
        output, errors = io.StringIO(), io.StringIO()
        with patch.dict(OBSIDIAN.VAULTS, self.vaults, clear=True), \
                patch.object(OBSIDIAN, "configuration", return_value=self.config), \
                patch.dict(os.environ, {"OBSIDIAN_CLI": "/fixture/obsidian-cli"}), \
                patch.object(subprocess, "run", side_effect=self.run_command), \
                patch.object(sys, "argv", [str(SCRIPT), "core", "navigation"]), \
                contextlib.redirect_stdout(output), contextlib.redirect_stderr(errors):
            try:
                code = OBSIDIAN.main()
            except SystemExit as error:
                code = error.code
        return code, output.getvalue(), errors.getvalue()

    def test_native_empty_response_with_zero_count_adds_navigation_once(self):
        code, output, errors = self.navigate()
        self.assertEqual(code, 0, errors)
        self.assertIn("2 added", output)
        self.assertEqual(self.count_queries, 1)
        self.assertEqual(len(self.bookmarks), 2)
        code, output, errors = self.navigate()
        self.assertEqual(code, 0, errors)
        self.assertIn("0 added, 2 already present", output)
        self.assertEqual(self.count_queries, 1)
        self.assertEqual(len(self.bookmarks), 2)

    def test_errors_and_conflicting_counts_cannot_be_treated_as_empty(self):
        cases = [
            ("No bookmarks found.\n", "", "1\n", "", 0),
            ("No bookmarks found.\n", "", "Error: unavailable\n", "", 0),
            ("No bookmarks found.\n", "", "0\n", "Error: unavailable\n", 0),
            ("No bookmarks found.\n", "Error: unavailable\n", "0\n", "", 0),
            ("No bookmarks found.\n", "", "0\n", "", 1),
            ("Error: unavailable\n", "", "0\n", "", 0),
            ("", "", "0\n", "", 0),
        ]
        for listing, listing_error, count, count_error, count_code in cases:
            with self.subTest(listing=listing, count=count, count_error=count_error):
                self.empty_response, self.empty_stderr = listing, listing_error
                self.count_response, self.count_stderr, self.count_code = count, count_error, count_code
                code, _, errors = self.navigate()
                self.assertNotEqual(code, 0)
                self.assertTrue(errors)
                self.assertEqual(self.bookmarks, [])
        self.empty_response, self.empty_stderr = "No bookmarks found.\n", ""
        self.count_response, self.count_stderr, self.count_code = "0\n", "", 0
        code, _, errors = self.navigate()
        self.assertEqual(code, 0, errors)
        self.assertEqual(len(self.bookmarks), 2)


if __name__ == "__main__":
    unittest.main()
