"""Local service state follows its owner without modifying a pinned SDK."""

import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest


SCRIPTS = Path(os.environ.get("DESEN_APP_SCRIPT_FIXTURE", Path(__file__).resolve().parents[1] / "scripts"))
PATH_KEYS = ["APP", "SOURCE", "WORKSPACE", "TARGET", "APP_STORAGE", "REGISTRY_STORAGE",
             "DISTRIBUTION_STORAGE", "REGISTRY_TOKEN"]


class RuntimePathTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.source = self.root / "source"
        self.app = self.source / "apps/editor"
        self.prepare(self.app)
        self.environment = {key: value for key, value in os.environ.items()
                            if not key.startswith("DESEN_") and key != "CARGO_TARGET_DIR"}

    def prepare(self, app):
        (app / "scripts").mkdir(parents=True)
        for name in ["paths.py", "dev-config.py", "registry-token.py"]:
            shutil.copyfile(SCRIPTS / name, app / "scripts" / name)
        (app / ".desen/dependencies/source-fixture").mkdir(parents=True)
        (app / "desen-source.lock.json").write_text(json.dumps({"dependency_bundle": ".desen/dependencies/source-fixture"}))
        (app / "bindings.json").write_text('{"api":"https://example.test"}')

    def run_script(self, name, app=None, overrides=None):
        return subprocess.run([sys.executable, "-B", str((app or self.app) / "scripts" / name)],
                              env=self.environment | (overrides or {}), capture_output=True, text=True, check=True)

    def paths(self, app=None, overrides=None):
        script = (app or self.app) / "scripts/paths.py"
        code = "import json,runpy,sys; values=runpy.run_path(sys.argv[1]); print(json.dumps({key:str(values[key]) if key in values else None for key in json.loads(sys.argv[2])}))"
        result = subprocess.run([sys.executable, "-B", "-c", code, str(script), json.dumps(PATH_KEYS)],
                                env=self.environment | (overrides or {}), capture_output=True, text=True, check=True)
        return json.loads(result.stdout)

    def test_checkout_location_does_not_change_application_ownership(self):
        paths = self.paths()
        self.assertEqual(paths["SOURCE"], str(self.app / ".desen/dependencies/source-fixture"))
        self.assertEqual(paths["WORKSPACE"], str(self.app))
        self.assertEqual(paths["TARGET"], str(self.app / "target"))
        self.assertEqual(paths["APP_STORAGE"], str(self.app / "storage"))
        self.assertEqual(paths["REGISTRY_STORAGE"], str(self.app / ".local/registry/storage"))
        self.assertEqual(paths["DISTRIBUTION_STORAGE"], str(self.app / ".local/distribution/storage"))
        self.assertEqual(paths["REGISTRY_TOKEN"], str(self.app / ".local/registry/.private/registry-token"))

    def test_scoped_overrides_are_independent_and_the_global_root_is_unused(self):
        overrides = {
            "DESEN_APP_STORAGE_ROOT": str(self.root / "external/projects"),
            "DESEN_REGISTRY_STORAGE_ROOT": str(self.root / "external/publications"),
            "DESEN_DISTRIBUTION_STORAGE_ROOT": str(self.root / "external/releases"),
            "DESEN_REGISTRY_TOKEN_FILE": str(self.root / "credentials/token"),
            "DESEN_STORAGE_ROOT": str(self.root / "obsolete-global-root"),
        }
        paths = self.paths(overrides=overrides)
        for name in ["APP", "REGISTRY", "DISTRIBUTION"]:
            self.assertEqual(paths[name + "_STORAGE"], overrides["DESEN_" + name + "_STORAGE_ROOT"])
        self.assertEqual(paths["REGISTRY_TOKEN"], overrides["DESEN_REGISTRY_TOKEN_FILE"])
        paths = self.paths(overrides={"DESEN_APP_STORAGE_ROOT": overrides["DESEN_APP_STORAGE_ROOT"],
                                      "DESEN_STORAGE_ROOT": overrides["DESEN_STORAGE_ROOT"]})
        self.assertEqual(paths["APP_STORAGE"], overrides["DESEN_APP_STORAGE_ROOT"])
        self.assertEqual(paths["REGISTRY_STORAGE"], str(self.app / ".local/registry/storage"))
        self.assertEqual(paths["DISTRIBUTION_STORAGE"], str(self.app / ".local/distribution/storage"))

    def test_standalone_configuration_and_token_do_not_mutate_the_pinned_sdk(self):
        app = self.root / "standalone"
        self.prepare(app)
        sdk = app / ".desen/dependencies/source-pinned"
        (sdk / "services/registry/src").mkdir(parents=True)
        (sdk / "services/registry/src/main.rs").write_text("// immutable SDK fixture\n")
        (app / "desen-source.lock.json").write_text(json.dumps({"dependency_bundle": ".desen/dependencies/source-pinned"}))
        before = {path.relative_to(sdk): path.read_bytes() for path in sdk.rglob("*") if path.is_file()}
        self.run_script("registry-token.py", app)
        self.run_script("dev-config.py", app)
        paths = self.paths(app)
        self.assertEqual(paths["SOURCE"], str(sdk))
        self.assertEqual(paths["TARGET"], str(app / "target"))
        config = json.loads((app / "target/desen-app/dev.json").read_text())
        backend, registry = config["processes"][:2]
        self.assertEqual(backend[backend.index("--root") + 1], str(app / "storage"))
        self.assertEqual(backend[backend.index("--registry-root") + 1], str(app / ".local/registry/storage"))
        self.assertEqual(registry[registry.index("--root") + 1], str(app / ".local/registry/storage"))
        self.assertEqual(registry[registry.index("--cli-releases") + 1], str(app / ".local/distribution/storage"))
        token = app / ".local/registry/.private/registry-token"
        self.assertEqual(registry[registry.index("--token-file") + 1], str(token))
        self.assertEqual(len(token.read_text()), 64)
        self.assertEqual(stat.S_IMODE(token.stat().st_mode), 0o600)
        self.assertEqual(stat.S_IMODE(token.parent.stat().st_mode), 0o700)
        self.assertEqual({path.relative_to(sdk): path.read_bytes() for path in sdk.rglob("*") if path.is_file()}, before)
        self.assertFalse((app / "storage").exists())

    def test_existing_registry_token_is_preserved_and_permissions_are_restricted(self):
        token = self.app / ".local/registry/.private/registry-token"
        token.parent.mkdir(parents=True)
        token.write_text("existing local credential")
        token.chmod(0o644)
        self.run_script("registry-token.py")
        self.run_script("registry-token.py")
        self.assertEqual(token.read_text(), "existing local credential")
        self.assertEqual(stat.S_IMODE(token.stat().st_mode), 0o600)
        self.assertFalse((self.source / "storage").exists())
        self.assertFalse((self.app / "storage").exists())
        self.assertFalse((self.app / ".local/registry/storage").exists())

    def test_token_file_override_creates_only_the_selected_credential(self):
        token = self.root / "external-credentials/registry-token"
        overrides = {"DESEN_REGISTRY_TOKEN_FILE": str(token)}
        self.run_script("registry-token.py", overrides=overrides)
        self.assertTrue(token.is_file())
        value = token.read_text()
        self.run_script("registry-token.py", overrides=overrides)
        self.assertEqual(token.read_text(), value)
        self.assertEqual(stat.S_IMODE(token.stat().st_mode), 0o600)
        self.assertEqual(stat.S_IMODE(token.parent.stat().st_mode), 0o700)
        self.assertFalse((self.source / "services/registry").exists())
        self.assertFalse((self.source / "storage").exists())

    def test_missing_or_escaping_sdk_lock_never_falls_back_to_the_parent_checkout(self):
        lock = self.app / "desen-source.lock.json"
        lock.unlink()
        result = subprocess.run([sys.executable, "-B", str(self.app / "scripts/paths.py"), "source"],
                                env=self.environment, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("SDK lock is missing", result.stderr)
        lock.write_text(json.dumps({"dependency_bundle": "../../crates"}))
        result = subprocess.run([sys.executable, "-B", str(self.app / "scripts/paths.py"), "source"],
                                env=self.environment, capture_output=True, text=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("must stay inside", result.stderr)


if __name__ == "__main__":
    unittest.main()
