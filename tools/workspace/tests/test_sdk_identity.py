"""Delivery provenance is part of an immutable installed SDK's identity."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(TOOLS))
import bootstrap_sdk as BOOTSTRAP
import build_sdk as BUILD
import pin_sdk as PIN


class SDKIdentityTests(unittest.TestCase):
    def test_unchanged_sources_at_different_git_revisions_have_separate_installations(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary).resolve()
            source = directory / "source"
            source.mkdir()
            contents = {
                "Cargo.toml": '[workspace]\nmembers = ["crates/core"]\n[workspace.package]\nversion = "0.1.0"\n',
                "Cargo.lock": 'version = 4\n\n[[package]]\nname = "core"\nversion = "0.1.0"\n',
                "crates/core/Cargo.toml": '[package]\nname = "core"\nversion = "0.1.0"\n',
                "crates/core/src/lib.rs": "pub fn value() -> u32 { 7 }\n",
                "docs/README.md": "# SDK reference\n",
                "AGENTS.md": "Read docs/README.md.\n",
            }
            for name, content in contents.items():
                path = source / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content)
            recipe = directory / "recipe.json"
            recipe.write_text('{"cargo":["crates/core"]}')
            env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                       GIT_AUTHOR_NAME="SDK fixture", GIT_AUTHOR_EMAIL="sdk@example.test",
                       GIT_COMMITTER_NAME="SDK fixture", GIT_COMMITTER_EMAIL="sdk@example.test")

            def git(*args):
                return subprocess.check_output(["git", "-c", "core.hooksPath=" + os.devnull, "-C", str(source), *args],
                                               env=env, stderr=subprocess.DEVNULL, text=True).strip()

            git("init", "--quiet")
            git("add", ".")
            git("commit", "--quiet", "-m", "Initial SDK fixture")
            first_revision = git("rev-parse", "HEAD")
            archive, first = BUILD.build(source, recipe, directory / "delivery")
            app = directory / "application"
            app.mkdir()
            first_sdk = PIN.pin(app, archive)
            original_bytes = {record["path"]: (first_sdk / record["path"]).read_bytes() for record in first["files"]}
            manifest = app / "Cargo.toml"
            manifest.write_text('[package]\nname = "consumer"\nversion = "0.1.0"\n[dependencies]\ncore = { path = "' + first["dependency_bundle"] + '/crates/core" }\n')
            (source / "unrelated-note.txt").write_text("This file is outside the reusable SDK inputs.\n")
            git("add", "unrelated-note.txt")
            git("commit", "--quiet", "-m", "Change unrelated fixture source")
            second_revision = git("rev-parse", "HEAD")
            second_archive, second = BUILD.build(source, recipe, directory / "delivery")
            self.assertNotEqual(first_revision, second_revision)
            self.assertEqual(first["source_sha256"], second["source_sha256"])
            self.assertNotEqual(first["installed_sha256"], second["installed_sha256"])
            try:
                second_sdk = PIN.pin(app, second_archive)
            except ValueError as error:
                self.fail(f"a valid delivery with different provenance must not collide with its predecessor: {error}")
            self.assertNotEqual(first_sdk, second_sdk)
            self.assertEqual(second["dependency_bundle"], ".desen/dependencies/source-" + second["installed_sha256"])
            self.assertIn(second["dependency_bundle"], manifest.read_text())
            self.assertNotIn(first["dependency_bundle"], manifest.read_text())
            self.assertEqual(BOOTSTRAP.install(app, verify_only=True), second_sdk)
            BOOTSTRAP.verify(first_sdk, first["files"])
            self.assertEqual(original_bytes, {record["path"]: (first_sdk / record["path"]).read_bytes() for record in first["files"]})
            self.assertEqual(json.loads((first_sdk / "desen-sdk.json").read_text())["origin_revision"], first_revision)
            self.assertEqual(json.loads((second_sdk / "desen-sdk.json").read_text())["origin_revision"], second_revision)
            repeated_archive, repeated = BUILD.build(source, recipe, directory / "repeated-delivery")
            self.assertEqual(second, repeated)
            self.assertEqual(second_archive.read_bytes(), repeated_archive.read_bytes())
            legacy_app = directory / "legacy-application"
            legacy_app.mkdir()
            legacy = dict(first, dependency_bundle=".desen/dependencies/source-" + first["source_sha256"][:16])
            (legacy_app / "desen-source.lock.json").write_text(json.dumps(legacy))
            legacy_sdk = BOOTSTRAP.install(legacy_app, archive)
            self.assertEqual(BOOTSTRAP.install(legacy_app, verify_only=True), legacy_sdk)
            BOOTSTRAP.verify(legacy_sdk, first["files"])


if __name__ == "__main__":
    unittest.main()
