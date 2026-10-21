"""Offline SDK delivery remains deterministic, private and application-local."""

import hashlib
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest


TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
import bootstrap_sdk as BOOTSTRAP
import build_sdk as BUILD
import export_app as EXPORT


class SDKTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.directory = Path(self.temporary.name).resolve()
        self.source = self.directory / "source"
        self.write("Cargo.toml", '[workspace]\nresolver = "3"\nmembers = ["crates/core"]\n[workspace.package]\nversion = "0.1.0"\n')
        self.write("Cargo.lock", 'version = 4\n\n[[package]]\nname = "core"\nversion = "0.1.0"\n\n[[package]]\nname = "unowned-app"\nversion = "0.1.0"\n')
        self.write("crates/core/Cargo.toml", '[package]\nname = "core"\nversion = "0.1.0"\n')
        self.write("crates/core/src/lib.rs", "pub fn value() -> u32 { 7 }\n")
        self.write("docs/README.md", "# SDK knowledge\n")
        self.write("AGENTS.md", "Read [the knowledge](docs/README.md).\n")
        self.recipe = self.write("recipe.json", '{"cargo":["crates/core"]}')
        self.archive, self.lock = BUILD.build(self.source, self.recipe, self.directory / "delivery")
        self.app = self.directory / "independent-app"
        self.app.mkdir()
        (self.app / "desen-source.lock.json").write_text(json.dumps(self.lock))

    def write(self, name, content):
        path = self.source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        return path

    def test_archive_is_reproducible_and_prunes_unowned_lock_packages(self):
        archive, lock = BUILD.build(self.source, self.recipe, self.directory / "second-delivery")
        self.assertEqual(archive.read_bytes(), self.archive.read_bytes())
        self.assertEqual(lock, self.lock)
        installed = BOOTSTRAP.install(self.app, self.archive)
        self.assertNotIn("unowned-app", (installed / "Cargo.lock").read_text())
        self.assertEqual((self.app / ".desen/sdk").resolve(), installed)

    def test_offline_install_and_verify_do_not_require_a_parent_checkout(self):
        installed = BOOTSTRAP.install(self.app, self.archive)
        self.assertTrue(installed.is_relative_to(self.app))
        self.assertEqual((installed / "crates/core/src/lib.rs").read_text(), "pub fn value() -> u32 { 7 }\n")
        self.assertEqual(BOOTSTRAP.install(self.app, verify_only=True), installed)
        self.assertEqual((installed / "crates/core/src/lib.rs").stat().st_mode & 0o777, 0o444)
        self.assertFalse((self.app / "target").exists())

    def test_changed_archive_is_rejected_before_installing(self):
        self.archive.write_bytes(self.archive.read_bytes() + b"changed")
        with self.assertRaisesRegex(ValueError, "locked SHA-256"):
            BOOTSTRAP.install(self.app, self.archive)
        self.assertFalse((self.app / self.lock["dependency_bundle"]).exists())

    def test_existing_sdk_tampering_is_detected(self):
        installed = BOOTSTRAP.install(self.app, self.archive)
        changed = installed / "crates/core/src/lib.rs"
        changed.chmod(0o644)
        changed.write_text("changed source")
        with self.assertRaisesRegex(ValueError, "differs from the lock"):
            BOOTSTRAP.install(self.app, verify_only=True)

    def test_installation_path_cannot_escape_the_application(self):
        self.lock["dependency_bundle"] = "../outside"
        (self.app / "desen-source.lock.json").write_text(json.dumps(self.lock))
        with self.assertRaisesRegex(ValueError, "unsafe SDK path"):
            BOOTSTRAP.install(self.app, self.archive)
        self.assertFalse((self.directory / "outside").exists())

    def test_sdk_recipe_cannot_include_an_application(self):
        self.write("apps/editor/Cargo.toml", '[package]\nname = "editor"\nversion = "0.1.0"\n')
        self.recipe.write_text('{"cargo":["apps/editor"]}')
        with self.assertRaisesRegex(ValueError, "reusable source owners"):
            BUILD.build(self.source, self.recipe, self.directory / "private-delivery")

    def test_canonical_application_copies_without_a_parent_checkout_or_manifest_changes(self):
        installed = BOOTSTRAP.install(self.app, self.archive)
        manifest = '[package]\nname = "independent"\nversion = "0.1.0"\n[dependencies]\ncore = { path = "' + self.lock["dependency_bundle"] + '/crates/core" }\n[workspace]\n'
        (self.app / "Cargo.toml").write_text(manifest)
        for name in ["storage", ".private", ".local", "artifacts"]:
            (self.app / name).mkdir()
            (self.app / name / "private-marker").write_text("literal private fixture")
        destination = self.directory / "copied-app"
        try:
            receipt = EXPORT.export_app(self.directory / "absent-upstream", self.app, destination)
        except ValueError as error:
            self.fail(f"an independent application must copy without its parent checkout: {error}")
        self.assertEqual((destination / "Cargo.toml").read_text(), manifest)
        self.assertEqual((destination / "desen-source.lock.json").read_bytes(), (self.app / "desen-source.lock.json").read_bytes())
        self.assertEqual(receipt["transformations"], [])
        self.assertEqual(receipt["application_sha256"], receipt["exported_application_sha256"])
        BOOTSTRAP.verify(destination / self.lock["dependency_bundle"], self.lock["files"])
        self.assertEqual((destination / ".desen/sdk").resolve(), destination / self.lock["dependency_bundle"])
        for name in ["storage", ".private", ".local", "artifacts"]:
            self.assertFalse((destination / name).exists())

    def test_canonical_application_rejects_a_dependency_in_its_parent_checkout(self):
        BOOTSTRAP.install(self.app, self.archive)
        (self.app / "Cargo.toml").write_text('[package]\nname = "independent"\nversion = "0.1.0"\n[dependencies]\ncore = { path = "../source/crates/core" }\n')
        with self.assertRaisesRegex(ValueError, "escapes its repository"):
            EXPORT.export_app(self.source, self.app, self.directory / "invalid-app")

    def test_canonical_workspace_dependency_cannot_escape_the_application(self):
        BOOTSTRAP.install(self.app, self.archive)
        for table in ['workspace.dependencies', 'patch.crates-io', 'replace']:
            with self.subTest(table=table):
                (self.app / "Cargo.toml").write_text('[package]\nname = "independent"\nversion = "0.1.0"\n[' + table + ']\ncore = { path = "../source/crates/core" }\n')
                with self.assertRaisesRegex(ValueError, "escapes its repository"):
                    EXPORT.export_app(self.source, self.app, self.directory / "invalid-workspace")

    def test_canonical_targets_cannot_read_parent_source_files(self):
        BOOTSTRAP.install(self.app, self.archive)
        for field in ['build = "../outside.rs"', 'workspace = ".."', 'readme = "../README.md"']:
            with self.subTest(field=field):
                (self.app / "Cargo.toml").write_text('[package]\nname = "independent"\nversion = "0.1.0"\n' + field + '\n')
                with self.assertRaisesRegex(ValueError, "escapes its repository"):
                    EXPORT.export_app(self.source, self.app, self.directory / "invalid-target")

    def test_sdk_recipe_cannot_include_private_root_state(self):
        relative = ".private/credential-marker"
        self.write(relative, "literal private fixture")
        self.recipe.write_text(json.dumps({"cargo": ["crates/core"], "files": [relative]}))
        with self.assertRaisesRegex(ValueError, "runtime storage or private state"):
            BUILD.build(self.source, self.recipe, self.directory / "private-root-delivery")

    def test_installed_cli_consumer_copies_without_sdk_or_parent_workspace(self):
        (self.app / "desen-source.lock.json").unlink()
        (self.app / "desen.package").mkdir()
        (self.app / "desen.package/package.dsn").write_text("package example/site\n")
        destination = self.directory / "installed-cli-consumer"
        try:
            receipt = EXPORT.export_app(self.directory / "absent-upstream", self.app, destination)
        except ValueError as error:
            self.fail(f"an installed-CLI package must copy without an upstream workspace: {error}")
        self.assertIsNone(receipt["dependency_bundle"])
        self.assertEqual(receipt["files"], [])
        self.assertEqual(receipt["transformations"], [])
        self.assertFalse((destination / ".desen").exists())
        self.assertEqual((destination / "desen.package/package.dsn").read_text(), "package example/site\n")

    def test_private_case_aliases_are_rejected_by_filesystem_identity(self):
        for name in ['.private', 'storage']:
            with self.subTest(owner=name):
                actual = self.write(name + '/private-marker', 'literal private fixture')
                alias = self.source / name.upper() / 'private-marker'
                if alias.exists() and alias.samefile(actual):
                    self.recipe.write_text(json.dumps({'cargo': ['crates/core'], 'files': [name.upper() + '/private-marker']}))
                    with self.assertRaisesRegex(ValueError, 'runtime storage or private state'):
                        BUILD.build(self.source, self.recipe, self.directory / ('alias-' + name))
                else:
                    public = self.write(name.upper() + '/public-source', 'distinct case-sensitive source')
                    self.assertEqual(EXPORT.source_path(public, (actual.parent,)), public.resolve())

    def test_application_case_aliases_cannot_enter_the_generic_sdk(self):
        actual = self.write('apps/editor/Cargo.toml', '[package]\nname = "editor"\nversion = "0.1.0"\n')
        alias = self.source / 'APPS/editor/Cargo.toml'
        if not alias.exists() or not alias.samefile(actual):
            public = self.write('APPS/public-source', 'distinct case-sensitive source')
            self.assertFalse(EXPORT.within_roots(public, (self.source / 'apps',)))
            return
        for field, relative in [('cargo', 'APPS/editor'), ('files', 'APPS/editor/Cargo.toml')]:
            with self.subTest(field=field):
                self.recipe.write_text(json.dumps({'cargo': [relative] if field == 'cargo' else ['crates/core'],
                                                   'files': [relative] if field == 'files' else []}))
                with self.assertRaisesRegex(ValueError, 'reusable source'):
                    BUILD.build(self.source, self.recipe, self.directory / ('app-alias-' + field))

    def test_owner_storage_is_pruned_when_a_source_directory_uses_case_aliases(self):
        actual = self.write('services/registry/Cargo.toml', '[package]\nname = "registry"\nversion = "0.1.0"\n')
        self.write('services/registry/src/lib.rs', '// generic registry source\n')
        self.write('services/registry/storage/private-marker', 'literal private fixture')
        alias = self.source / 'SERVICES/REGISTRY/Cargo.toml'
        directory = 'SERVICES/REGISTRY' if alias.exists() and alias.samefile(actual) else 'services/registry'
        self.recipe.write_text(json.dumps({'cargo': [directory]}))
        _, lock = BUILD.build(self.source, self.recipe, self.directory / 'registry-case-delivery')
        self.assertFalse(any(item['path'].endswith('/storage/private-marker') for item in lock['files']))
        self.assertTrue(any(item['path'].endswith('/src/lib.rs') for item in lock['files']))


if __name__ == "__main__":
    unittest.main()
