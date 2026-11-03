import hashlib
import importlib.util
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[3]
SOURCE = ROOT / "tools/distribution/release.py"
SPEC = importlib.util.spec_from_file_location("desen_release", SOURCE)
RELEASE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RELEASE)
VERSION = "0.1.0-dev.8"
TARGET = "aarch64-apple-darwin"


class DistributionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="desen-distribution-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.binary = self.root / "desen"
        self.binary.write_text('#!/bin/sh\ncase "$1" in --version) printf "desen 0.1.0\\n";; --engine-version) printf "desen-engine 1.0.0\\n";; *) exit 2;; esac\n')
        self.binary.chmod(0o755)
        self.web = self.root / "web"
        self.web.mkdir()
        for name in ["index.html", "desen.js", "engine.js", "worker.js", "worker-engine.js"]:
            (self.web / name).write_text(name)
        (self.web / "desen_shell_web.wasm").write_bytes(b"\0asm\x01\0\0\0")
        self.output = self.root / "server"
        self.archive = RELEASE.build(self.binary, self.web, self.output, VERSION, TARGET)
        self.bin = self.root / "commands"
        self.bin.mkdir()
        curl = self.bin / "curl"
        curl.write_text('''#!/bin/sh
set -eu
url= destination=
while [ "$#" -gt 0 ]; do
  case "$1" in
    --output) destination=$2; shift 2;;
    --proto|--proto-redir|--tlsv1.2|--connect-timeout|--max-time|--max-filesize) case "$1" in --tlsv1.2) shift;; *) shift 2;; esac;;
    https://distribution.test/*|http://127.0.0.1:8000/*) url=$1; shift;;
    --disable|--fail|--location|--silent|--show-error) shift;;
    *) exit 90;;
  esac
done
printf '%s\\n' "$url" >> "$TEST_REQUESTS"
path=${url#https://distribution.test/}
path=${path#http://127.0.0.1:8000/}
cp "$TEST_SERVER/$path" "$destination"
''')
        curl.chmod(0o755)
        uname = self.bin / "uname"
        uname.write_text('#!/bin/sh\ncase "$1" in -s) echo "${TEST_OS:-Darwin}";; -m) echo "${TEST_ARCH:-arm64}";; *) exit 1;; esac\n')
        uname.chmod(0o755)
        self.prefix = self.root / "local"
        self.requests = self.root / "requests"
        self.env = {**os.environ, "PATH": f"{self.bin}:{os.environ['PATH']}", "TEST_SERVER": str(self.output), "TEST_REQUESTS": str(self.requests)}

    def install(self, *args, env=None):
        return subprocess.run(["sh", str(ROOT / "tools/distribution/install.sh"), "--server", "https://distribution.test", "--prefix", str(self.prefix), *args], env=env or self.env, capture_output=True, text=True)

    def checksum(self, update_manifest=True):
        digest = hashlib.sha256(self.archive.read_bytes()).hexdigest()
        (self.archive.parent / "SHA256SUMS").write_text(f"{digest}  {self.archive.name}\n")
        if update_manifest:
            path = self.archive.parent / "manifest.json"
            manifest = json.loads(path.read_text())
            manifest["artifacts"][TARGET]["sha256"] = digest
            manifest["artifacts"][TARGET]["bytes"] = self.archive.stat().st_size
            path.write_text(json.dumps(manifest, sort_keys=True, indent=2) + "\n")

    def rewrite_archive(self, change):
        entries = []
        with tarfile.open(self.archive, "r:gz") as archive:
            for entry in archive:
                entries.append((entry, archive.extractfile(entry).read()))
        with tarfile.open(self.archive, "w:gz") as archive:
            change(entries)
            for entry, data in entries:
                archive.addfile(entry, io.BytesIO(data) if entry.isfile() else None)
        self.checksum()

    def test_runtime_archive_carries_the_exact_full_font_notices(self):
        notice = (ROOT / "crates/desen-core/fonts/THIRD-PARTY-NOTICES.txt").read_bytes()
        with tarfile.open(self.archive, "r:gz") as archive:
            self.assertIn("web/THIRD-PARTY-NOTICES.txt", archive.getnames())
            self.assertEqual(archive.extractfile("web/THIRD-PARTY-NOTICES.txt").read(), notice)
            metadata = json.loads(archive.extractfile("release.json").read())
            self.assertEqual(metadata["files"]["web/THIRD-PARTY-NOTICES.txt"], hashlib.sha256(notice).hexdigest())
        installed = self.install("--version", VERSION)
        self.assertEqual(installed.returncode, 0, installed.stderr)
        self.assertEqual((self.prefix / "lib/desen" / VERSION / TARGET / "web/THIRD-PARTY-NOTICES.txt").read_bytes(), notice)

    def test_release_is_reproducible_immutable_and_has_runtime_hashes(self):
        before = self.archive.read_bytes()
        self.assertEqual(RELEASE.build(self.binary, self.web, self.output, VERSION, TARGET).read_bytes(), before)
        with tarfile.open(self.archive, "r:gz") as archive:
            metadata = json.loads(archive.extractfile("release.json").read())
            self.assertEqual(metadata["version"], VERSION)
            self.assertEqual(metadata["engine"], "1.0.0")
            self.assertEqual(metadata["files"]["bin/desen"], hashlib.sha256(self.binary.read_bytes()).hexdigest())
        (self.web / "desen.js").write_text("changed")
        with self.assertRaisesRegex(ValueError, "immutable"):
            RELEASE.build(self.binary, self.web, self.output, VERSION, TARGET)
        self.assertEqual(self.archive.read_bytes(), before)

    def test_installer_selects_one_version_and_preserves_shell_configuration(self):
        home = self.root / "home"
        home.mkdir()
        profile = home / ".zshrc"
        profile.write_text("preserve this shell configuration\n")
        result = self.install("--version", VERSION, env={**self.env, "HOME": str(home)})
        self.assertEqual(result.returncode, 0, result.stderr)
        binary = self.prefix / "bin/desen"
        self.assertTrue(binary.is_symlink())
        self.assertEqual(subprocess.check_output([str(binary), "--version"], text=True), "desen 0.1.0\n")
        self.assertEqual(subprocess.check_output([str(binary), "--engine-version"], text=True), "desen-engine 1.0.0\n")
        self.assertEqual((binary.resolve().parent.parent / "web/desen.js").read_text(), "desen.js")
        self.assertEqual(profile.read_text(), "preserve this shell configuration\n")
        self.assertEqual(self.requests.read_text().splitlines(), [
            f"https://distribution.test/releases/{VERSION}/manifest.json",
            f"https://distribution.test/releases/{VERSION}/SHA256SUMS",
            f"https://distribution.test/releases/{VERSION}/{self.archive.name}",
        ])
        self.assertIn("Add", result.stdout)
        again = self.install("--version", VERSION)
        self.assertEqual(again.returncode, 0, again.stderr)
        binary.resolve().write_text("changed binary")
        self.assertNotEqual(self.install("--version", VERSION).returncode, 0)

    def test_bad_checksum_cannot_change_existing_command(self):
        self.prefix.mkdir()
        (self.prefix / "bin").mkdir()
        existing = self.prefix / "bin/desen"
        existing.write_text("existing command")
        self.archive.write_bytes(self.archive.read_bytes() + b"changed")
        result = self.install("--version", VERSION)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("differs", result.stderr)
        self.assertEqual(existing.read_text(), "existing command")
        self.assertFalse((self.prefix / "lib").exists())

    def test_tar_traversal_and_links_are_rejected_before_extraction(self):
        original = self.archive.read_bytes()
        for name, kind in [("../outside", tarfile.REGTYPE), ("web/linked.js", tarfile.SYMTYPE), ("web/hard.js", tarfile.LNKTYPE), ("web/desen.js", tarfile.REGTYPE)]:
            self.archive.write_bytes(original)
            def change(entries):
                entry = tarfile.TarInfo(name)
                entry.type = kind
                entry.linkname = "../../outside"
                entry.size = 1 if kind == tarfile.REGTYPE else 0
                entries.append((entry, b"x"))
            self.rewrite_archive(change)
            result = self.install("--version", VERSION)
            self.assertNotEqual(result.returncode, 0, name)
            self.assertFalse(self.prefix.exists())
            self.assertFalse((self.root / "outside").exists())

    def test_version_metadata_mismatch_is_rejected_after_verified_download(self):
        def change(entries):
            for index, (entry, data) in enumerate(entries):
                if entry.name == "release.txt":
                    data = data.replace(VERSION.encode(), b"0.1.0-dev.9")
                    entry.size = len(data)
                    entries[index] = (entry, data)
        self.rewrite_archive(change)
        result = self.install("--version", VERSION)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("metadata differs", result.stderr)
        self.assertFalse(self.prefix.exists())

    def test_manifest_identity_errors_stop_before_downloading_the_archive(self):
        path = self.archive.parent / "manifest.json"
        original = json.loads(path.read_text())
        for changed in [{"format": 2}, {"version": "0.1.0-dev.9"}, {"engine": "01.0.0"}]:
            path.write_text(json.dumps({**original, **changed}, indent=2) + "\n")
            result = self.install("--version", VERSION)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("manifest differs", result.stderr)
        self.assertFalse(self.prefix.exists())
        self.assertTrue(all(url.endswith("manifest.json") for url in self.requests.read_text().splitlines()))

    def test_downloader_failure_cannot_be_masked_by_a_partial_manifest(self):
        curl = self.bin / "curl"
        curl.write_text(curl.read_text() + "exit 22\n")
        result = self.install("--version", VERSION)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cannot download release manifest", result.stderr)
        self.assertFalse(self.prefix.exists())

    def test_changed_archive_and_checksums_cannot_override_an_immutable_manifest(self):
        self.archive.write_bytes(self.archive.read_bytes() + b"changed")
        self.checksum(update_manifest=False)
        result = self.install("--version", VERSION)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("manifest and release checksums differ", result.stderr)
        self.assertFalse(self.prefix.exists())

    def test_manifest_artifact_name_and_size_must_match_the_selected_release(self):
        path = self.archive.parent / "manifest.json"
        original = json.loads(path.read_text())
        for changed in [{"file": "another.tar.gz"}, {"bytes": 1}]:
            manifest = {**original, "artifacts": {TARGET: {**original["artifacts"][TARGET], **changed}}}
            path.write_text(json.dumps(manifest, sort_keys=True, indent=2) + "\n")
            result = self.install("--version", VERSION)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("differs", result.stderr)
            self.assertFalse(self.prefix.exists())

    def test_missing_version_and_unverified_platform_stop_before_archive_download(self):
        result = self.install()
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(self.requests.exists())
        result = self.install("--version", VERSION, env={**self.env, "TEST_OS": "Linux", "TEST_ARCH": "x86_64"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("does not include", result.stderr)
        self.assertEqual(len(self.requests.read_text().splitlines()), 1)
        self.assertFalse(self.prefix.exists())

    def test_linux_installs_its_verified_artifact_from_the_same_release(self):
        target = "x86_64-unknown-linux-gnu"
        archive = RELEASE.build(self.binary, self.web, self.output, VERSION, target)
        manifest = json.loads((archive.parent / "manifest.json").read_text())
        self.assertEqual(set(manifest["artifacts"]), {TARGET, target})
        result = self.install("--version", VERSION, env={**self.env, "TEST_OS": "Linux", "TEST_ARCH": "x86_64"})
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.requests.read_text().splitlines()[-1],
                         f"https://distribution.test/releases/{VERSION}/{archive.name}")
        installed = (self.prefix / "bin/desen").resolve().parent.parent
        self.assertEqual(installed.name, target)
        self.assertEqual(installed.parent.name, VERSION)

    def test_prefix_symlinks_and_insecure_servers_are_rejected_before_download(self):
        actual = self.root / "actual"
        actual.mkdir()
        self.prefix.symlink_to(actual, target_is_directory=True)
        result = self.install("--version", VERSION)
        self.assertNotEqual(result.returncode, 0)
        self.assertFalse(self.requests.exists())
        for server in ["http://distribution.test", "https://user@distribution.test", "https://distribution.test?token=secret"]:
            result = subprocess.run(["sh", str(ROOT / "tools/distribution/install.sh"), "--version", VERSION, "--server", server], env=self.env, capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0)
        self.assertEqual(list(actual.iterdir()), [])

    def test_loopback_http_installs_the_same_verified_release(self):
        result = subprocess.run(["sh", str(ROOT / "tools/distribution/install.sh"), "--version", VERSION, "--server", "http://127.0.0.1:8000", "--prefix", str(self.prefix)], env=self.env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.prefix / "bin/desen").is_symlink())
        self.assertTrue(all(url.startswith("http://127.0.0.1:8000/") for url in self.requests.read_text().splitlines()))


if __name__ == "__main__":
    unittest.main()
