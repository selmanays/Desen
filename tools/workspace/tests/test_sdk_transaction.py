"""Failed SDK updates preserve the application's last working source pin."""

import copy
import json
import os
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch


TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
import bootstrap_sdk as BOOTSTRAP
import build_sdk as BUILD
import pin_sdk as PIN


class SDKTransactionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name).resolve()
        self.source = self.directory / "source"
        self.source.mkdir()
        self.write("Cargo.toml", '[workspace]\nmembers = ["crates/core"]\n[workspace.package]\nversion = "0.1.0"\n')
        self.write("Cargo.lock", 'version = 4\n\n[[package]]\nname = "core"\nversion = "0.1.0"\n')
        self.write("crates/core/Cargo.toml", '[package]\nname = "core"\nversion = "0.1.0"\n')
        self.write("crates/core/src/lib.rs", "pub fn value() -> u32 { 7 }\n")
        self.write("docs/README.md", "# SDK reference\n")
        self.write("AGENTS.md", "Read docs/README.md.\n")
        self.recipe = self.write("recipe.json", '{"cargo":["crates/core"]}')
        self.old_archive, self.old_lock = BUILD.build(self.source, self.recipe, self.directory / "old-delivery")
        self.app = self.directory / "application"
        self.app.mkdir()
        (self.app / "desen-source.lock.json").write_text(json.dumps(self.old_lock))
        self.old_sdk = BOOTSTRAP.install(self.app, self.old_archive)
        (self.app / "scripts").mkdir()
        (self.app / "scripts/bootstrap-sdk.py").write_text("# previous bootstrap\n")
        (self.app / "scripts/bootstrap-sdk.py").chmod(0o755)
        for relative, prefix in [("Cargo.toml", ""), ("tests/Cargo.toml", "../")]:
            path = self.app / relative
            path.parent.mkdir(exist_ok=True)
            path.write_text('[package]\nname = "consumer"\nversion = "0.1.0"\n[dependencies]\ncore = { path = "' + prefix + self.old_lock["dependency_bundle"] + '/crates/core" }\n')
        (self.app / "desen-source.json").write_text('{"previous":"installation receipt"}\n')
        self.write("crates/core/src/lib.rs", "pub fn value() -> u32 { 8 }\n")
        self.archive, self.lock = BUILD.build(self.source, self.recipe, self.directory / "new-delivery")
        self.control_files = [self.app / name for name in ["Cargo.toml", "tests/Cargo.toml", "scripts/bootstrap-sdk.py", "desen-source.lock.json", "desen-source.json"]]

    def write(self, name, content):
        path = self.source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        return path

    def state(self):
        alias = self.app / ".desen/sdk"
        return {
            "files": {str(path.relative_to(self.app)): (path.read_bytes(), path.stat().st_mode & 0o777) for path in self.control_files},
            "alias": os.readlink(alias) if alias.is_symlink() else None,
        }

    def assert_original_sdk(self):
        BOOTSTRAP.verify(self.old_sdk, self.old_lock["files"])

    def test_verify_rejects_missing_or_wrong_alias_without_repairing_it(self):
        alias = self.app / ".desen/sdk"
        for target in [None, "dependencies/unrelated-source"]:
            with self.subTest(target=target):
                alias.unlink(missing_ok=True)
                if target is not None:
                    alias.symlink_to(target, target_is_directory=True)
                before = self.state()
                with self.assertRaisesRegex(ValueError, "alias"):
                    BOOTSTRAP.install(self.app, verify_only=True)
                self.assertEqual(self.state(), before)
                self.assert_original_sdk()

    def test_invalid_archive_or_inventory_never_changes_the_working_pin(self):
        for invalid_inventory in [False, True]:
            with self.subTest(invalid_inventory=invalid_inventory):
                before = self.state()
                lock = copy.deepcopy(self.lock)
                if invalid_inventory:
                    lock["files"][0]["sha256"] = "0" * 64
                else:
                    lock["archive"]["sha256"] = "0" * 64
                candidate = self.directory / "candidate-lock.json"
                candidate.write_text(json.dumps(lock))
                with self.assertRaisesRegex(ValueError, "differs from the lock|locked SHA-256"):
                    PIN.pin(self.app, self.archive, candidate)
                self.assertEqual(self.state(), before)
                self.assert_original_sdk()

    def test_receipt_write_failure_preserves_all_existing_files_and_alias(self):
        before = self.state()
        write_bytes, write_text = Path.write_bytes, Path.write_text

        def fail_receipt_bytes(path, content, *args, **kwargs):
            if path.name == "desen-source.json":
                raise OSError("injected receipt write failure")
            return write_bytes(path, content, *args, **kwargs)

        def fail_receipt_text(path, content, *args, **kwargs):
            if path.name == "desen-source.json":
                raise OSError("injected receipt write failure")
            return write_text(path, content, *args, **kwargs)

        with patch.object(Path, "write_bytes", fail_receipt_bytes), patch.object(Path, "write_text", fail_receipt_text):
            with self.assertRaisesRegex(OSError, "receipt write failure"):
                PIN.pin(self.app, self.archive)
        self.assertEqual(self.state(), before)
        self.assert_original_sdk()

    def test_archive_read_failure_preserves_the_working_pin(self):
        before = self.state()
        with patch.object(tarfile, "open", side_effect=OSError("injected archive read failure")):
            with self.assertRaisesRegex(OSError, "archive read failure"):
                PIN.pin(self.app, self.archive)
        self.assertEqual(self.state(), before)
        self.assert_original_sdk()

    def test_replacement_failure_restores_files_already_committed(self):
        replace = os.replace
        for relative in ["Cargo.toml", "scripts/bootstrap-sdk.py", "desen-source.lock.json", "desen-source.json", ".desen/sdk"]:
            with self.subTest(replacement=relative):
                before = self.state()
                failed = False

                def fail_replacement(source, destination, *args, **kwargs):
                    nonlocal failed
                    if Path(destination) == self.app / relative and not failed:
                        failed = True
                        raise OSError("injected replacement failure")
                    return replace(source, destination, *args, **kwargs)

                with patch.object(os, "replace", fail_replacement):
                    with self.assertRaisesRegex(OSError, "replacement failure"):
                        PIN.pin(self.app, self.archive)
                self.assertTrue(failed)
                self.assertEqual(self.state(), before)
                self.assert_original_sdk()
        installed = PIN.pin(self.app, self.archive)
        self.assertEqual(installed, self.app / self.lock["dependency_bundle"])
        self.assertEqual(BOOTSTRAP.install(self.app, verify_only=True), installed)
        self.assertEqual(json.loads((self.app / "desen-source.lock.json").read_text()), self.lock)
        receipt = json.loads((self.app / "desen-source.json").read_text())
        self.assertEqual(receipt["installed_sha256"], self.lock["installed_sha256"])
        for relative in ["Cargo.toml", "tests/Cargo.toml"]:
            content = (self.app / relative).read_text()
            self.assertIn(self.lock["dependency_bundle"], content)
            self.assertNotIn(self.old_lock["dependency_bundle"], content)
        self.assertEqual((self.app / "scripts/bootstrap-sdk.py").read_bytes(), (TOOLS / "bootstrap_sdk.py").read_bytes())
        self.assertEqual((self.app / "scripts/bootstrap-sdk.py").stat().st_mode & 0o777, 0o755)
        self.assert_original_sdk()

    def test_alias_write_failure_preserves_bootstrap_and_pin_state(self):
        before = self.state()
        symlink_to = Path.symlink_to

        def fail_alias(path, *args, **kwargs):
            if path.name == "sdk" and path.is_relative_to(self.app / ".desen"):
                raise OSError("injected alias write failure")
            return symlink_to(path, *args, **kwargs)

        with patch.object(Path, "symlink_to", fail_alias):
            with self.assertRaisesRegex(OSError, "alias write failure"):
                PIN.pin(self.app, self.archive)
        self.assertEqual(self.state(), before)
        self.assert_original_sdk()

    def test_bootstrap_alias_failure_preserves_original_alias(self):
        alias = self.app / ".desen/sdk"
        previous = os.readlink(alias)
        alias.unlink()
        alias.symlink_to("dependencies/prior-alias", target_is_directory=True)
        before = self.state()
        replace = os.replace

        def fail_alias_replacement(source, destination, *args, **kwargs):
            if Path(destination) == alias:
                raise OSError("injected alias replacement failure")
            return replace(source, destination, *args, **kwargs)

        with patch.object(os, "replace", fail_alias_replacement):
            with self.assertRaisesRegex(OSError, "alias replacement failure"):
                BOOTSTRAP.install(self.app, self.old_archive)
        self.assertEqual(self.state(), before)
        self.assert_original_sdk()
        self.assertNotEqual(os.readlink(alias), previous)


if __name__ == "__main__":
    unittest.main()
