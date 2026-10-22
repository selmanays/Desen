"""Evidence snapshots preserve bytes and refuse unsafe or changing inputs."""

import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


BACKUP = Path(os.environ.get("DESEN_EVIDENCE_BACKUP", Path(__file__).resolve().parents[1] / "backup_evidence.py"))


class EvidenceBackupTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.source = self.root / "evidence"
        self.source.mkdir()
        (self.source / "proof.bin").write_bytes(b"verified proof\x00\xff")
        (self.source / "proof.bin").chmod(0o640)
        self.destination = self.root / "backup"

    def command(self, *arguments):
        return subprocess.run([sys.executable, "-B", str(BACKUP), *map(str, arguments)],
                              text=True, capture_output=True)

    def create(self):
        result = self.command("snapshot", "--source", self.source, "--destination", self.destination,
                              "--copy-mode", "copy", "--apply")
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def module(self):
        specification = importlib.util.spec_from_file_location("evidence_backup", BACKUP)
        module = importlib.util.module_from_spec(specification)
        specification.loader.exec_module(module)
        return module

    def test_default_is_read_only_and_does_not_create_a_destination(self):
        result = self.command("snapshot", "--source", self.source, "--destination", self.destination)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["status"], "planned")
        self.assertFalse(self.destination.exists())
        self.assertEqual(list(self.root.iterdir()), [self.source])

    def test_snapshot_can_be_verified_without_the_original_and_preserves_inert_links_and_modes(self):
        (self.source / "old-absolute-link").symlink_to("/unavailable/historical/path")
        (self.source / "relative-link").symlink_to("proof.bin")
        result = self.create()
        self.assertEqual(result["symlinks"], 2)
        self.assertEqual(self.destination.stat().st_mode & 0o777, 0o700)
        self.assertEqual((self.destination / "data/proof.bin").stat().st_mode & 0o777, 0o640)
        self.assertEqual(os.readlink(self.destination / "data/old-absolute-link"), "/unavailable/historical/path")
        shutil.rmtree(self.source)
        checked = self.command("verify", self.destination)
        self.assertEqual(checked.returncode, 0, checked.stderr)
        self.assertEqual(json.loads(checked.stdout)["status"], "verified")

    def test_readback_rejects_changed_bytes_modes_and_manifest(self):
        self.create()
        proof = self.destination / "data/proof.bin"
        original = proof.read_bytes()
        proof.write_bytes(b"damaged evidence")
        self.assertNotEqual(self.command("verify", self.destination).returncode, 0)
        proof.write_bytes(original)
        proof.chmod(0o600)
        self.assertNotEqual(self.command("verify", self.destination).returncode, 0)
        proof.chmod(0o640)
        manifest = self.destination / "manifest.json"
        manifest.write_text(manifest.read_text() + " ")
        self.assertNotEqual(self.command("verify", self.destination).returncode, 0)

    def test_unsafe_destinations_and_root_symlinks_do_not_replace_or_export_source_data(self):
        self.create()
        original = (self.destination / "manifest.json").read_bytes()
        for source, destination in [
            (self.source, self.destination),
            (self.source, self.source / "nested"),
        ]:
            result = self.command("snapshot", "--source", source, "--destination", destination,
                                  "--copy-mode", "copy", "--apply")
            self.assertNotEqual(result.returncode, 0)
        alias = self.root / "source-alias"
        alias.symlink_to(self.source, target_is_directory=True)
        result = self.command("snapshot", "--source", alias, "--destination", self.root / "escaped",
                              "--copy-mode", "copy", "--apply")
        self.assertNotEqual(result.returncode, 0)
        parent = self.root / "destination-alias"
        parent.symlink_to(self.root, target_is_directory=True)
        result = self.command("snapshot", "--source", self.source, "--destination", parent / "escaped",
                              "--copy-mode", "copy", "--apply")
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse((self.root / "escaped").exists())
        self.assertEqual((self.destination / "manifest.json").read_bytes(), original)

    def test_source_mutation_aborts_finalization_and_keeps_a_private_failed_partial(self):
        self.create()
        module = self.module()
        original_copy = module.copy_evidence

        def changed_after_copy(source, destination, mode):
            original_copy(source, destination, mode)
            (source / "proof.bin").write_bytes(b"a new concurrent result")

        destination = self.root / "concurrent-backup"
        with mock.patch.object(module, "copy_evidence", side_effect=changed_after_copy):
            with self.assertRaisesRegex(ValueError, "source changed"):
                module.snapshot(self.source, destination, apply=True, copy_mode="copy")
        self.assertFalse(destination.exists())
        partials = list(self.root.glob(".concurrent-backup.partial-*"))
        self.assertEqual(len(partials), 1)
        self.assertEqual(partials[0].stat().st_mode & 0o777, 0o700)
        self.assertEqual(json.loads((partials[0] / "failure.json").read_text())["status"], "failed")
        self.assertEqual((self.source / "proof.bin").read_bytes(), b"a new concurrent result")

    def test_clone_failure_never_falls_back_to_full_copy(self):
        self.create()
        module = self.module()
        destination = self.root / "clone-failure"
        with mock.patch.object(module.sys, "platform", "darwin"), \
                mock.patch.object(module, "clone_file", side_effect=OSError("cloning unavailable")), \
                mock.patch.object(module.shutil, "copy2") as fallback:
            with self.assertRaisesRegex(ValueError, "backup failed"):
                module.snapshot(self.source, destination, apply=True)
            fallback.assert_not_called()
        self.assertFalse(destination.exists())

    def test_final_destination_created_during_backup_is_never_overwritten(self):
        self.create()
        module = self.module()
        original_rename = module.exclusive_rename
        destination = self.root / "raced-backup"

        def concurrent_destination(source, target):
            target.mkdir()
            (target / "keep.txt").write_text("another completed operation")
            original_rename(source, target)

        with mock.patch.object(module, "exclusive_rename", side_effect=concurrent_destination):
            with self.assertRaisesRegex(ValueError, "backup failed"):
                module.snapshot(self.source, destination, apply=True, copy_mode="copy")
        self.assertEqual((destination / "keep.txt").read_text(), "another completed operation")
        partials = list(self.root.glob(".raced-backup.partial-*"))
        self.assertEqual(len(partials), 1)
        with self.assertRaisesRegex(ValueError, "failed partial"):
            module.verify(partials[0])


if __name__ == "__main__":
    unittest.main()
