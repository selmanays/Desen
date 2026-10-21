"""Standalone source exports preserve ownership without copying local data."""

import importlib.util
import hashlib
import json
from pathlib import Path
import tempfile
import tomllib
import unittest


SPEC = importlib.util.spec_from_file_location("export_app", Path(__file__).resolve().parents[1] / "export_app.py")
EXPORT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(EXPORT)


class ExportTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / "source"
        self.root.mkdir()
        self.app = self.root / "apps/sample"
        self.write("Cargo.toml", '[workspace]\nresolver = "3"\nmembers = ["crates/core", "apps/sample"]\n[workspace.package]\nversion = "1.2.3"\n[workspace.dependencies]\ncore = { path = "crates/core" }\n[workspace.lints.rust]\nunused_must_use = "deny"\n')
        self.write("Cargo.lock", "# local lock\nversion = 4\n")
        self.write("crates/core/Cargo.toml", '[package]\nname = "core"\nversion.workspace = true\n[lints]\nworkspace = true\n')
        self.write("crates/core/src/lib.rs", "pub fn value() -> u32 { 7 }\n")
        self.write("apps/sample/Cargo.toml", '[package]\nname = "sample"\nversion = "1.0.0"\nedition = "2024"\n[dependencies]\ncore = { path = "../../crates/core" }\n')
        self.write("apps/sample/src/main.rs", "fn main() {}\n")

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
        return path

    def export(self, name="export"):
        destination = (Path(self.temp.name) / name).resolve()
        return destination, EXPORT.export_app(self.root, self.app, destination)

    def test_dependencies_are_local_pinned_and_resolve_inside_export(self):
        destination, receipt = self.export()
        manifest = tomllib.loads((destination / "Cargo.toml").read_text())
        dependency = (destination / manifest["dependencies"]["core"]["path"]).resolve()
        self.assertTrue(dependency.is_relative_to(destination))
        self.assertEqual((dependency / "src/lib.rs").read_text(), "pub fn value() -> u32 { 7 }\n")
        bundle = destination / receipt["dependency_bundle"]
        workspace = tomllib.loads((bundle / "Cargo.toml").read_text())["workspace"]
        self.assertEqual(workspace["members"], ["crates/core"])
        self.assertEqual(workspace["package"]["version"], "1.2.3")
        self.assertEqual((destination / "Cargo.lock").read_bytes(), (self.root / "Cargo.lock").read_bytes())
        self.assertEqual(json.loads((destination / "desen-source.json").read_text()), receipt)
        self.assertIn("cargo test --offline --all-targets", (destination / "EXPORT.md").read_text())

    def test_cache_and_personal_state_are_not_exported(self):
        private = ["target/build/output", ".private/token", ".git/config", ".obsidian/workspace.json",
                   ".obsidian/workspace-mobile.json", ".obsidian/bookmarks.json", ".obsidian/workspaces.json",
                   ".obsidian/cache.json", ".obsidian/cache/search.json"]
        for relative in private:
            self.write("apps/sample/" + relative, "private or regenerable")
        self.write("apps/sample/.obsidian/app.json", "{}")
        self.write("apps/sample/fixtures/workspace.json", "{\"source\":true}")
        self.write("apps/sample/desen.package/assets/fonts/target/font.ttf", "authored asset")
        self.write("apps/sample/desen.package/assets/.obsidian/bookmarks.json", "authored bytes")
        destination, _ = self.export()
        for relative in private:
            self.assertFalse((destination / relative).exists())
        self.assertTrue((destination / ".obsidian/app.json").exists())
        self.assertTrue((destination / "fixtures/workspace.json").exists())
        self.assertTrue((destination / "desen.package/assets/fonts/target/font.ttf").exists())
        self.assertTrue((destination / "desen.package/assets/.obsidian/bookmarks.json").exists())

    def test_source_hash_covers_dependency_content_and_workspace_policy(self):
        _, first = self.export("first")
        self.write("crates/core/src/lib.rs", "pub fn value() -> u32 { 8 }\n")
        _, second = self.export("second")
        self.assertNotEqual(first["dependency_source_sha256"], second["dependency_source_sha256"])
        manifest = self.root / "Cargo.toml"
        manifest.write_text(manifest.read_text().replace('"1.2.3"', '"1.2.4"'))
        _, third = self.export("third")
        self.assertNotEqual(second["dependency_source_sha256"], third["dependency_source_sha256"])

    def test_application_storage_is_private_but_authored_storage_assets_are_source(self):
        self.write("apps/sample/storage/accounts/test-account.json", "private account fixture")
        self.write("apps/sample/storage/projects/test-project/history/revision.json", "private history fixture")
        self.write("apps/sample/src/storage/parser.rs", "// ordinary source module\n")
        self.write("apps/sample/desen.package/assets/storage/example.bin", "authored asset")
        destination, receipt = self.export()
        self.assertFalse((destination / "storage").exists())
        self.assertTrue((destination / "src/storage/parser.rs").exists())
        self.assertEqual((destination / "desen.package/assets/storage/example.bin").read_text(), "authored asset")
        self.assertFalse(any(item["path"].startswith("storage/") for item in receipt["application_files"]))

    def test_standalone_runtime_state_is_private_but_authored_local_assets_are_source(self):
        self.write("apps/sample/.local/registry/storage/packages/private.dsn", "private publication fixture")
        self.write("apps/sample/.local/registry/.private/registry-token", "private credential fixture")
        self.write("apps/sample/.local/distribution/storage/releases/cli.bin", "local delivery fixture")
        self.write("apps/sample/desen.package/assets/.local/example.bin", "authored asset")
        self.write("apps/sample/src/.local/input.bin", "ordinary source fixture")
        destination, receipt = self.export()
        self.assertFalse((destination / ".local").exists())
        self.assertEqual((destination / "desen.package/assets/.local/example.bin").read_text(), "authored asset")
        self.assertTrue((destination / "src/.local/input.bin").exists())
        self.assertFalse(any(item["path"].startswith(".local/") for item in receipt["application_files"]))

    def test_explicit_dependencies_cannot_include_standalone_runtime_state(self):
        relative = "apps/sample/.local/registry/storage/private.dsn"
        self.write(relative, "private explicit dependency fixture")
        self.write("apps/sample/desen-source-dependencies.json", json.dumps({"files": [relative]}))
        with self.assertRaisesRegex(ValueError, "runtime storage"):
            self.export()

    def test_registry_storage_is_private_but_storage_tool_source_is_pinned(self):
        self.write("services/registry/Cargo.toml", '[package]\nname = "registry"\nversion = "1.0.0"\n')
        self.write("services/registry/src/lib.rs", "pub fn value() {}\n")
        self.write("services/registry/storage/private/registry-token", "private registry token fixture")
        self.write("services/registry/storage/packages/example/1.0.0/package.bin", "private publication fixture")
        self.write("tools/storage/relocate.py", "# ordinary development source\n")
        self.write("apps/sample/desen-source-dependencies.json", '{"cargo": ["services/registry"], "files": ["tools/storage/relocate.py"]}')
        destination, receipt = self.export()
        bundle = destination / receipt["dependency_bundle"]
        self.assertFalse((bundle / "services/registry/storage").exists())
        self.assertTrue((bundle / "services/registry/src/lib.rs").exists())
        self.assertTrue((bundle / "tools/storage/relocate.py").exists())
        self.assertFalse(any(item["path"].startswith("services/registry/storage/") for item in receipt["files"]))

    def test_explicit_dependency_extras_cannot_include_owner_storage(self):
        for owner in ["apps/sample", "services/registry", "tools/distribution"]:
            with self.subTest(owner=owner):
                relative = owner + "/storage/private/test-token"
                self.write(relative, "private explicit dependency fixture")
                self.write("apps/sample/desen-source-dependencies.json", json.dumps({"files": [relative]}))
                with self.assertRaisesRegex(ValueError, "runtime storage"):
                    self.export(owner.replace("/", "-"))

    def test_application_artifacts_are_private_but_authored_artifact_assets_are_source(self):
        self.write("apps/sample/artifacts/session/private.log", "literal private test marker")
        self.write("apps/sample/desen.package/assets/artifacts/input.bin", "authored artifact asset")
        self.write("apps/sample/desen.package/assets/.private/input.bin", "authored private-named asset")
        self.write("apps/sample/src/artifacts/input.bin", "ordinary source fixture")
        destination, receipt = self.export()
        self.assertFalse((destination / "artifacts").exists())
        self.assertTrue((destination / "src/artifacts/input.bin").exists())
        self.assertEqual((destination / "desen.package/assets/artifacts/input.bin").read_text(), "authored artifact asset")
        self.assertTrue((destination / "desen.package/assets/.private/input.bin").exists())
        self.assertFalse(any(item["path"].startswith("artifacts/") for item in receipt["application_files"]))

    def test_explicit_files_cannot_include_owner_credentials_or_artifacts(self):
        for owner in ["apps/sample/.private", "apps/sample/artifacts", "services/registry/.private", "tools/distribution/.private"]:
            with self.subTest(owner=owner):
                relative = owner + "/private-marker.txt"
                self.write(relative, "literal private test marker")
                self.write("apps/sample/desen-source-dependencies.json", json.dumps({"files": [relative]}))
                with self.assertRaisesRegex(ValueError, "runtime storage or private state"):
                    self.export(owner.replace("/", "-"))

    def test_explicit_cargo_dependencies_cannot_include_owner_private_state(self):
        for owner in ["apps/sample/.private", "apps/sample/artifacts", "services/registry/.private", "tools/distribution/.private"]:
            with self.subTest(owner=owner):
                relative = owner + "/private-crate"
                self.write(relative + "/Cargo.toml", '[package]\nname = "private-fixture"\nversion = "1.0.0"\n')
                self.write(relative + "/src/lib.rs", "// literal private test marker\n")
                self.write("apps/sample/desen-source-dependencies.json", json.dumps({"cargo": [relative]}))
                with self.assertRaisesRegex(ValueError, "runtime storage or private state"):
                    self.export(owner.replace("/", "-"))

    def test_transitive_cargo_dependencies_cannot_include_registry_credentials(self):
        self.write("services/registry/.private/private-crate/Cargo.toml", '[package]\nname = "private-fixture"\nversion = "1.0.0"\n')
        self.write("services/registry/.private/private-crate/src/lib.rs", "// literal private test marker\n")
        core = self.root / "crates/core/Cargo.toml"
        core.write_text(core.read_text() + '\n[dependencies]\nprivate-fixture = { path = "../../services/registry/.private/private-crate" }\n')
        with self.assertRaisesRegex(ValueError, "runtime storage or private state"):
            self.export()

    def test_explicit_private_aliases_are_rejected_before_resolving_symlinks(self):
        owner = self.root / "services/registry/.private"
        owner.mkdir(parents=True)
        (owner / "file-alias").symlink_to(self.root / "crates/core/src/lib.rs")
        (owner / "cargo-alias").symlink_to(self.root / "crates/core", target_is_directory=True)
        for field, name in [("files", "file-alias"), ("cargo", "cargo-alias")]:
            with self.subTest(field=field):
                self.write("apps/sample/desen-source-dependencies.json", json.dumps({field: [f"services/registry/.private/{name}"]}))
                with self.assertRaisesRegex(ValueError, "runtime storage or private state"):
                    self.export(field)

    def test_derived_shell_wasm_is_excluded_without_dropping_authored_wasm(self):
        self.write("crates/desen-shell-web/Cargo.toml", '[package]\nname = "web"\nversion = "1.0.0"\n')
        self.write("crates/desen-shell-web/src/lib.rs", "pub fn value() {}\n")
        output = "crates/desen-shell-web/web/desen_shell_web.wasm"
        self.write(output, "obsolete generated output")
        self.write("crates/core/fixtures/runtime.wasm", "test fixture")
        self.write("apps/sample/desen.package/assets/desen_shell_web.wasm", "authored asset")
        self.write("apps/sample/desen-source-dependencies.json", '{"cargo": ["crates/desen-shell-web"]}')
        destination, receipt = self.export()
        bundle = destination / receipt["dependency_bundle"]
        self.assertFalse((bundle / output).exists())
        self.assertTrue((bundle / "crates/core/fixtures/runtime.wasm").exists())
        self.assertTrue((destination / "desen.package/assets/desen_shell_web.wasm").exists())
        self.assertNotIn(output, {item["path"] for item in receipt["files"]})
        self.assertEqual(receipt["excluded_generated_outputs"][0]["path"], output)

    def test_existing_destination_is_preserved(self):
        destination, _ = self.export()
        before = (destination / "src/main.rs").read_bytes()
        with self.assertRaisesRegex(ValueError, "already exists"):
            EXPORT.export_app(self.root, self.app, destination)
        self.assertEqual((destination / "src/main.rs").read_bytes(), before)

    def test_destination_cannot_inherit_the_source_workspace(self):
        with self.assertRaisesRegex(ValueError, "outside the source repository"):
            EXPORT.export_app(self.root, self.app, self.root / ".work/export")

    def test_metadata_inheritance_must_be_fixed_in_the_source_application(self):
        manifest = self.app / "Cargo.toml"
        manifest.write_text(manifest.read_text().replace('version = "1.0.0"', "version.workspace = true"))
        with self.assertRaisesRegex(ValueError, "own package metadata"):
            self.export()

    def test_dependency_outside_repository_is_rejected(self):
        manifest = self.app / "Cargo.toml"
        manifest.write_text(manifest.read_text().replace('"../../crates/core"', '"../../../elsewhere"'))
        with self.assertRaisesRegex(ValueError, "escapes source repository"):
            self.export()

    def test_optional_native_test_driver_stays_with_application(self):
        self.write("apps/sample/tests/acceptance/native/smoke.rs", "// consumer expectations\n")
        self.write("crates/core/src/native.rs", '#[path = "../../../apps/sample/tests/acceptance/native/smoke.rs"]\nmod smoke;\n')
        destination, receipt = self.export()
        native = destination / receipt["dependency_bundle"] / "crates/core/src/native.rs"
        relative = native.read_text().split('"')[1]
        expected = destination / "tests/acceptance/native/smoke.rs"
        self.assertEqual((native.parent / relative).resolve(), expected)

    def test_other_consumers_are_explicitly_unavailable_instead_of_dangling_paths(self):
        self.write("apps/elsewhere/tests.rs", "// another consumer\n")
        self.write("crates/core/src/optional.rs", '#[path = "../../../apps/elsewhere/tests.rs"]\nmod elsewhere;\n')
        destination, receipt = self.export()
        source = (destination / receipt["dependency_bundle"] / "crates/core/src/optional.rs").read_text()
        self.assertIn("compile_error!", source)
        self.assertNotIn("#[path", source)
        self.assertEqual(receipt["excluded_consumers"], [{"source": "crates/core/src/optional.rs", "consumer": "apps/elsewhere/tests.rs"}])

    def test_explicit_tools_and_launch_configuration_are_pinned(self):
        self.write("crates/runner/Cargo.toml", '[package]\nname = "runner"\nversion.workspace = true\n')
        self.write("crates/runner/src/main.rs", "fn main() {}\n")
        self.write("tools/launch.py", "print('launch')\n")
        self.write("apps/sample/desen-source-dependencies.json", json.dumps({"cargo": ["crates/runner"], "files": ["tools/launch.py"]}))
        destination, receipt = self.export()
        bundle = destination / receipt["dependency_bundle"]
        self.assertTrue((bundle / "crates/runner/src/main.rs").is_file())
        self.assertTrue((bundle / "tools/launch.py").is_file())
        self.assertIn("tools/launch.py", {record["path"] for record in receipt["files"]})

    def test_upstream_links_resolve_to_the_pinned_sources_or_an_exclusion_record(self):
        self.write("docs/rule.md", "# Upstream rule\n")
        self.write("apps/elsewhere/README.md", "# Another application\n")
        self.write("apps/sample/README.md", "[core](../../crates/core/src/lib.rs:1) and [excluded](../elsewhere/README.md)\n\n```md\n[example](../missing.md)\n```\n`[literal](../literal.md)`\n")
        destination, receipt = self.export()
        readme = (destination / "README.md").read_text()
        self.assertIn(receipt["dependency_bundle"] + "/crates/core/src/lib.rs:1", readme)
        self.assertNotIn("../elsewhere", readme)
        self.assertEqual(receipt["excluded_links"], [{"source": "apps/sample/README.md", "target": "../elsewhere/README.md", "reason": "outside the pinned export"}])
        self.assertFalse((destination / "apps/elsewhere").exists())
        self.assertIn("[example](../missing.md)", readme)
        self.assertIn("`[literal](../literal.md)`", readme)

    def test_package_only_application_keeps_upstream_rules_without_a_cargo_workspace(self):
        (self.app / "Cargo.toml").unlink()
        self.write("AGENTS.md", "Read [the rule](docs/rule.md).\n")
        self.write("docs/rule.md", "# Language rule\n")
        self.write("apps/sample/desen.package/package.dsn", "// source\n")
        destination = (Path(self.temp.name) / "export").resolve()
        receipt = EXPORT.export_app(self.root, self.app, destination, legacy=True)
        bundle = destination / receipt["dependency_bundle"]
        self.assertTrue((bundle / "AGENTS.md").is_file())
        self.assertTrue((bundle / "docs/rule.md").is_file())
        self.assertFalse((bundle / "Cargo.toml").exists())
        self.assertNotIn("crates/core/src/lib.rs", {record["path"] for record in receipt["files"]})
        self.assertIn("desen check --package desen.package --bindings bindings.json", (destination / "EXPORT.md").read_text())

    def test_standalone_cargo_roots_materialize_upstream_profiles_and_record_exported_hashes(self):
        upstream = self.root / "Cargo.toml"
        upstream.write_text(upstream.read_text() + '\n[profile.dev]\nopt-level = 1\ndebug = "line-tables-only"\n[profile.release]\nlto = true\n')
        source = self.app / "Cargo.toml"
        source.write_text(source.read_text() + '\n[profile.dev]\nopt-level = 2\n')
        original = source.read_bytes()
        self.write("apps/sample/tests/acceptance/Cargo.toml", '[package]\nname = "acceptance"\nversion = "1.0.0"\nedition = "2024"\n')
        self.write("apps/sample/tests/acceptance/src/lib.rs", "// independent test root\n")
        destination, receipt = self.export()
        for relative, level in [("Cargo.toml", 2), ("tests/acceptance/Cargo.toml", 1)]:
            exported = destination / relative
            profiles = tomllib.loads(exported.read_text())["profile"]
            self.assertEqual(profiles["dev"], {"opt-level": level, "debug": "line-tables-only"})
            self.assertTrue(profiles["release"]["lto"])
            record = next(item for item in receipt["exported_application_files"] if item["path"] == relative)
            self.assertEqual(record["sha256"], hashlib.sha256(exported.read_bytes()).hexdigest())
        self.assertEqual(source.read_bytes(), original)
        self.assertNotEqual(receipt["application_sha256"], receipt["exported_application_sha256"])
        self.assertEqual({item["destination"] for item in receipt["transformations"]}, {"Cargo.toml", "tests/acceptance/Cargo.toml"})
        self.assertTrue(all(item["source_sha256"] == hashlib.sha256(upstream.read_bytes()).hexdigest() for item in receipt["transformations"]))

    def test_nested_workspace_members_use_their_application_workspace_profiles(self):
        upstream = self.root / "Cargo.toml"
        upstream.write_text(upstream.read_text() + '\n[profile.dev]\nopt-level = 1\n')
        manifest = self.app / "Cargo.toml"
        manifest.write_text(manifest.read_text() + '\n[workspace]\nmembers = ["member"]\n')
        self.write("apps/sample/member/Cargo.toml", '[package]\nname = "member"\nversion = "1.0.0"\nedition = "2024"\n')
        self.write("apps/sample/member/src/lib.rs", "// workspace member\n")
        destination, receipt = self.export()
        self.assertEqual(tomllib.loads((destination / "Cargo.toml").read_text())["profile"]["dev"]["opt-level"], 1)
        self.assertNotIn("profile", tomllib.loads((destination / "member/Cargo.toml").read_text()))
        self.assertEqual([item["destination"] for item in receipt["transformations"]], ["Cargo.toml"])


if __name__ == "__main__":
    unittest.main()
