"""Version policy applies to owned products without traversing another owner."""

import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[3]
SPEC = importlib.util.spec_from_file_location("development_versions", ROOT / "scripts/check-versions.py")
VERSIONS = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(VERSIONS)


class ProductVersionTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name) / "independent"
        self.root.mkdir()
        self.write("version-policy.json", json.dumps({"format": 1, "cargo": ["Cargo.toml"], "npm": ["package.json"], "packages": ["desen.package/package.dsn"], "versions": ["VERSION"], "profiles": ["deployment.json"]}))
        self.write("Cargo.toml", '[workspace]\nmembers = ["crates/core"]\n[workspace.package]\nversion = "0.2.0"\n')
        self.write("crates/core/Cargo.toml", '[package]\nname = "core"\nversion.workspace = true\n')
        self.write("package.json", '{"version":"0.2.0-dev.3"}')
        self.write("desen.package/package.dsn", 'desen 1\n\npackage owner/design\n  version: "0.1.2"\n  engine: "1.0"\n')
        self.write("VERSION", "0.2.0-dev.3\n")
        self.write("deployment.json", '{"package":"owner/design@0.1.2"}')

    def write(self, relative, content):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        return path

    def test_own_product_versions_pass_with_inherited_cargo_and_separate_engine_protocol(self):
        self.assertEqual(len(VERSIONS.check(self.root)), 6)

    def test_stable_and_stable_prerelease_versions_fail_in_each_product_surface(self):
        for value in ["1.0.0", "1.0.0-beta.1", "2.0.0-dev.1"]:
            for relative, content in [
                ("Cargo.toml", '[package]\nname="product"\nversion="' + value + '"\n'),
                ("package.json", json.dumps({"version": value})),
                ("desen.package/package.dsn", 'desen 1\npackage owner/design\n  version: "' + value + '"\n'),
                ("VERSION", value),
                ("deployment.json", json.dumps({"package": "owner/design@" + value})),
            ]:
                with self.subTest(value=value, path=relative):
                    path = self.root / relative
                    original = path.read_text()
                    path.write_text(content)
                    with self.assertRaisesRegex(ValueError, "not a development version"):
                        VERSIONS.check(self.root)
                    path.write_text(original)

    def test_workspace_member_cannot_hide_a_stable_explicit_version(self):
        self.write("crates/core/Cargo.toml", '[package]\nname="core"\nversion="1.0.0"\n')
        with self.assertRaisesRegex(ValueError, "crates/core/Cargo.toml"):
            VERSIONS.check(self.root)

    def test_owned_cargo_lock_versions_are_checked_but_third_party_versions_are_not(self):
        lock = self.write("Cargo.lock", 'version=4\n[[package]]\nname="core"\nversion="0.2.0"\n[[package]]\nname="external"\nversion="1.0.0"\nsource="registry+https://example.invalid"\n')
        self.assertEqual(len(VERSIONS.check(self.root)), 7)
        lock.write_text(lock.read_text().replace('version="0.2.0"', 'version="1.0.0"'))
        with self.assertRaisesRegex(ValueError, "not a development version"):
            VERSIONS.check(self.root)

    def test_requested_sdk_version_is_checked_without_reading_the_installed_sdk(self):
        path = self.root / "version-policy.json"
        policy = json.loads(path.read_text())
        policy["sdk"] = ["desen-source.lock.json"]
        path.write_text(json.dumps(policy))
        lock = self.write("desen-source.lock.json", '{"version":"0.1.0","files":[]}')
        self.assertEqual(len(VERSIONS.check(self.root)), 7)
        lock.write_text('{"version":"1.0.0","files":[]}')
        with self.assertRaisesRegex(ValueError, "pinned SDK version"):
            VERSIONS.check(self.root)

    def test_installed_dependencies_third_party_history_and_parent_are_not_scanned(self):
        for relative in [".desen/sdk/Cargo.toml", "storage/project/history/package.dsn", "target/package.json", "fixtures/user-package/package.dsn"]:
            self.write(relative, "this is intentionally not parsed: 1.0.0")
        (self.root.parent / "Cargo.toml").write_text("invalid parent workspace")
        self.assertEqual(len(VERSIONS.check(self.root)), 6)

    def test_policy_cannot_reach_another_owner_or_mutable_data(self):
        for relative in ["../Cargo.toml", "storage/private/package.dsn", ".desen/sdk/Cargo.toml"]:
            with self.subTest(path=relative):
                with self.assertRaisesRegex(ValueError, "not owned source"):
                    VERSIONS.owned_path(self.root, relative)

    def test_selected_delivery_is_checked_before_a_build(self):
        result = subprocess.run([sys.executable, "-B", str(ROOT / "scripts/check-versions.py"), "--value", "1.0.0-beta.9"], text=True, capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("not a development version", result.stderr)

    def test_independent_local_guard_needs_neither_parent_nor_sdk(self):
        self.write("scripts/check-versions.py", (ROOT / "scripts/check-versions.py").read_text())
        result = subprocess.run([sys.executable, "-B", str(self.root / "scripts/check-versions.py")], cwd=self.root.parent, text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("6 development product versions", result.stdout)


if __name__ == "__main__":
    unittest.main()
