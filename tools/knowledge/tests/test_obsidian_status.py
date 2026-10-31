"""The status entrypoint distinguishes real process state from CLI readiness."""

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
SPEC = importlib.util.spec_from_file_location("obsidian_status_subject", SCRIPT)
OBSIDIAN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OBSIDIAN)


class ObsidianStatusTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name).resolve()
        self.vault = self.directory / "docs"
        self.vault.mkdir()
        (self.vault / "README.md").write_text("# Knowledge\n")
        self.config = self.directory / "obsidian.json"
        self.config.write_text(json.dumps({"vaults": {"local-id": {"path": str(self.vault), "open": True}}}))
        self.runs, self.forwards = [], []
        self.process_output = "/Applications/Obsidian.app/Contents/MacOS/Obsidian\n"
        self.identity_output = str(self.vault) + "\n"
        self.identity_returncode = 0

    def run_command(self, arguments, **kwargs):
        self.runs.append(arguments)
        if arguments[0] in {"ps", "tasklist"}:
            return subprocess.CompletedProcess(arguments, 0, self.process_output, "")
        if arguments[-2:] == ["vault", "info=path"]:
            return subprocess.CompletedProcess(arguments, self.identity_returncode, self.identity_output, "")
        if "bookmarks" in arguments:
            return subprocess.CompletedProcess(arguments, 0, "[]", "")
        return subprocess.CompletedProcess(arguments, 0, "", "")

    def forward_command(self, arguments, **kwargs):
        self.forwards.append(arguments)
        return 0

    def invoke(self, *arguments, platform="darwin", runner=None, cli="/fixture/obsidian-cli"):
        output, errors = io.StringIO(), io.StringIO()
        with patch.object(sys, "argv", [str(SCRIPT), *arguments]), patch.object(sys, "platform", platform), \
                patch.object(OBSIDIAN, "configuration", return_value=self.config), \
                patch.dict(os.environ, {"OBSIDIAN_CLI": cli}), \
                patch.object(subprocess, "run", side_effect=runner or self.run_command), \
                patch.object(subprocess, "call", side_effect=self.forward_command), \
                contextlib.redirect_stdout(output), contextlib.redirect_stderr(errors):
            try:
                code = OBSIDIAN.main()
            except SystemExit as error:
                code = error.code
            except (OSError, ValueError, TypeError, AttributeError, subprocess.TimeoutExpired) as error:
                self.fail(f"status must report access failures instead of raising {type(error).__name__}")
        return code, output.getvalue(), errors.getvalue()

    def status(self, **kwargs):
        code, output, errors = self.invoke("core", "status", **kwargs)
        self.assertTrue(output.strip(), "status must return a structured process/readiness result")
        return code, json.loads(output), errors

    def test_closed_ignores_stale_open_registration_and_never_calls_the_cli(self):
        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            for platform, process in [("darwin", "/usr/bin/python3\n"), ("linux", "python3\n"),
                                      ("win32", '"python.exe","42","Console","1","1,024 K"\n')]:
                with self.subTest(platform=platform):
                    self.runs.clear()
                    self.process_output = process
                    code, result, _ = self.status(platform=platform)
                    self.assertEqual(code, 0)
                    self.assertEqual(result["status"], "closed")
                    self.assertEqual(result["access"], "markdown")
                    self.assertEqual(result["process"], "not-running")
                    self.assertEqual(len(self.runs), 1)
                    self.assertIn(self.runs[0][0], {"ps", "tasklist"})
                    self.assertEqual(self.forwards, [])

    def test_ready_requires_identity_roundtrip_and_preserves_forwarding_and_navigation(self):
        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            for platform, process in [("darwin", self.process_output), ("linux", "/usr/lib/obsidian/obsidian\n"),
                                      ("win32", '"Obsidian.exe","42","Console","1","1,024 K"\n')]:
                with self.subTest(platform=platform):
                    self.runs.clear()
                    self.process_output = process
                    code, result, _ = self.status(platform=platform)
                    self.assertEqual(code, 0)
                    self.assertEqual(result["status"], "open-ready")
                    self.assertEqual(result["access"], "obsidian")
                    self.assertEqual(self.runs[-1][1:], ["vault=local-id", "vault", "info=path"])
            for command, argument in [("read", "file=README"), ("search", "query=knowledge")]:
                code, _, _ = self.invoke("core", command, argument)
                self.assertEqual(code, 0)
                self.assertEqual(self.forwards[-1], ["/fixture/obsidian-cli", "vault=local-id", command, argument])
            code, output, _ = self.invoke("core", "navigation")
            self.assertEqual(code, 0)
            self.assertIn("1 added", output)

    def test_open_wrong_vault_or_cli_failure_is_an_error_without_markdown_success(self):
        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            for stdout, returncode in [(str(self.directory / "wrong-vault"), 0), ("CLI unavailable", 1)]:
                with self.subTest(stdout=stdout):
                    self.identity_output, self.identity_returncode = stdout, returncode
                    code, result, _ = self.status()
                    self.assertNotEqual(code, 0)
                    self.assertEqual(result["status"], "open-unavailable")
                    self.assertIsNone(result["access"])
                    self.assertTrue(result["error"])
                    self.assertEqual(self.forwards, [])
            self.identity_output, self.identity_returncode = str(self.vault), 0
            for config in [{"vaults": {}}, {"vaults": {"local-id": {"path": None}}}, []]:
                with self.subTest(config=config):
                    self.config.write_text(json.dumps(config))
                    code, result, _ = self.status()
                    self.assertEqual(result["status"], "open-unavailable")
                    self.assertNotEqual(code, 0)
                    self.assertIsNone(result["access"])
            is_file = Path.is_file

            def no_bundled_cli(path):
                return False if path.name == "obsidian-cli" else is_file(path)

            with patch.object(OBSIDIAN.shutil, "which", return_value=None), \
                    patch.object(Path, "is_file", no_bundled_cli):
                code, result, _ = self.status(cli="")
                self.assertEqual(result["status"], "open-unavailable")
                self.assertNotEqual(code, 0)
                self.assertIsNone(result["access"])
                self.assertIn("enable the official Obsidian CLI", result["error"])

    def test_open_timeout_is_unavailable_without_forwarding_status(self):
        def timeout_identity(arguments, **kwargs):
            if arguments[0] in {"ps", "tasklist"}:
                return self.run_command(arguments, **kwargs)
            raise subprocess.TimeoutExpired(arguments, kwargs.get("timeout", 5))

        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            code, result, _ = self.status(runner=timeout_identity)
        self.assertNotEqual(code, 0)
        self.assertEqual(result["status"], "open-unavailable")
        self.assertIsNone(result["access"])
        self.assertEqual(self.forwards, [])

    def test_registered_alias_confirms_the_same_physical_vault(self):
        alias = self.directory / "previous-location"
        alias.symlink_to(self.vault, target_is_directory=True)
        self.config.write_text(json.dumps({"vaults": {"local-id": {"path": str(alias), "open": True}}}))
        self.identity_output = str(alias) + "\n"
        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            code, result, _ = self.status()
        self.assertEqual(code, 0)
        self.assertEqual(result["status"], "open-ready")
        self.assertEqual(result["vault"], str(self.vault))
        self.assertEqual(self.runs[-1][1:], ["vault=local-id", "vault", "info=path"])

    def test_registered_alias_preserves_scoped_read_forwarding(self):
        alias = self.directory / "previous-location"
        alias.symlink_to(self.vault, target_is_directory=True)
        self.config.write_text(json.dumps({"vaults": {"local-id": {"path": str(alias), "open": True}}}))
        self.identity_output = str(alias) + "\n"
        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            code, _, errors = self.invoke("core", "read", "path=README.md")
        self.assertEqual(code, 0, errors)
        self.assertEqual(self.forwards, [["/fixture/obsidian-cli", "vault=local-id", "read", "path=README.md"]])

    def test_failed_process_detection_is_unknown_and_never_calls_the_cli(self):
        def process_failure(arguments, **kwargs):
            if arguments[0] in {"ps", "tasklist"}:
                raise OSError("process inventory unavailable")
            return self.run_command(arguments, **kwargs)

        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            code, result, _ = self.status(runner=process_failure)
        self.assertNotEqual(code, 0)
        self.assertEqual(result["status"], "unknown")
        self.assertIsNone(result["access"])
        self.assertEqual(self.runs, [])
        self.assertEqual(self.forwards, [])

    def test_helpers_or_generic_electron_alone_are_unknown_without_cli_launch(self):
        with patch.dict(OBSIDIAN.VAULTS, {"core": self.vault}, clear=True):
            for processes in ["/Applications/Obsidian.app/Contents/MacOS/Obsidian Helper\n", "electron\n", ""]:
                with self.subTest(processes=processes):
                    self.runs.clear()
                    self.process_output = processes
                    code, result, _ = self.status()
                    self.assertNotEqual(code, 0)
                    self.assertEqual(result["status"], "unknown")
                    self.assertEqual(len(self.runs), 1)
                    self.assertEqual(self.forwards, [])

    def test_trial_scopes_are_available_through_the_existing_main_interface(self):
        expected = {"tasks": "apps/trials/tasks/docs", "release-card": "apps/trials/release-card/docs"}
        for scope, relative in expected.items():
            with self.subTest(scope=scope):
                code, output, _ = self.invoke("--path", scope)
                self.assertEqual(code, 0)
                self.assertEqual(output.strip(), str((OBSIDIAN.ROOT / relative).resolve()))


if __name__ == "__main__":
    unittest.main()
