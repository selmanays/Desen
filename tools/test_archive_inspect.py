#!/usr/bin/env python3
"""Run the real archive helper against complete designer output files."""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

TOOL = Path(sys.argv.pop(1)).resolve()


class ArchiveInspectTest(unittest.TestCase):
    def package(self, source="page home\n\nthing root\n  structure.screen: true\n"):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        (root / "pages").mkdir()
        (root / "assets/images").mkdir(parents=True)
        (root / "package.dsn").write_text('desen 1\n\npackage acme/designed\n  version: "0.0.0"\n  engine: "1.0"\n  entry: root\n')
        (root / "pages/home.dsn").write_text(source)
        image = Path(__file__).resolve().parents[1] / "crates/desen-render-cpu/tests/reference/rounded-rect.png"
        (root / "assets/images/chosen.png").write_bytes(image.read_bytes())
        result = subprocess.run([TOOL, root], capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        archive = root / "designer output.dsnpkg"
        archive.write_bytes(result.stdout)
        return archive

    def inspect(self, archive):
        return subprocess.run([TOOL, "--inspect", archive], capture_output=True)

    def test_inspect_checks_the_real_archive_without_changing_designer_bytes(self):
        archive = self.package()
        before = hashlib.sha256(archive.read_bytes()).digest()
        result = self.inspect(archive)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, b"acme/designed\n")
        self.assertEqual(hashlib.sha256(archive.read_bytes()).digest(), before)

    def test_invalid_design_is_rejected_by_the_real_checker(self):
        archive = self.package("page home\n\nthing root\n  structure.screen: true\n  content.text.value: unknown-call()\n")
        result = self.inspect(archive)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(b"D2602", result.stderr)
        self.assertEqual(result.stdout, b"")

    def test_malformed_archive_bytes_are_not_repaired(self):
        archive = self.package()
        archive.write_bytes(b"DSNPKG1\nunterminated path")
        result = self.inspect(archive)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, b"")
        self.assertIn(b"archive truncated at byte", result.stderr)


if __name__ == "__main__":
    unittest.main()
