import json
import os
from pathlib import Path
import runpy
import sys
import tempfile
import types
import unittest
from unittest.mock import patch


APP = Path(__file__).resolve().parents[1]
SCRIPT = Path(os.environ.get("DESEN_DEV_CONFIG_SCRIPT", APP / "scripts/dev-config.py"))


class DevelopmentConfigTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.app = self.root / "editor"
        self.target = self.app / "target"
        self.app.mkdir()
        (self.app / "bindings.json").write_text('{"api":"https://editor.test"}')

    def configure(self, arguments=()):
        paths = types.ModuleType("paths")
        paths.APP, paths.TARGET = self.app, self.target
        paths.APP_STORAGE = self.app / "storage"
        paths.REGISTRY_STORAGE = self.app / ".local/registry/storage"
        paths.DISTRIBUTION_STORAGE = self.app / ".local/distribution/storage"
        paths.REGISTRY_TOKEN = self.app / ".local/registry/.private/registry-token"
        with patch.dict(sys.modules, {"paths": paths}), patch.object(sys, "argv", [str(SCRIPT), *arguments]):
            runpy.run_path(str(SCRIPT), run_name="__main__")
        return json.loads((self.target / "desen-app/dev.json").read_text())

    def test_services_use_only_the_application_owner_roots(self):
        config = self.configure()
        self.assertEqual(config["port"], 8000)
        self.assertEqual(len(config["processes"]), 3)
        backend, registry = config["processes"][:2]
        self.assertEqual(backend[backend.index("--root") + 1], str(self.app / "storage"))
        self.assertEqual(backend[backend.index("--registry-root") + 1], str(self.app / ".local/registry/storage"))
        self.assertEqual(registry[registry.index("--root") + 1], str(self.app / ".local/registry/storage"))
        self.assertEqual(registry[registry.index("--token-file") + 1], str(self.app / ".local/registry/.private/registry-token"))
        self.assertEqual(registry[registry.index("--cli-releases") + 1], str(self.app / ".local/distribution/storage"))
        self.assertEqual(config["routes"][-1], {"prefix": "/", "upstream": "http://127.0.0.1:8080", "preserve_host": True})

    def test_portfolio_arguments_are_rejected_without_neighbor_discovery(self):
        with self.assertRaises(SystemExit) as raised:
            self.configure(["--sites"])
        self.assertEqual(raised.exception.code, 2)
        self.assertFalse((self.target / "desen-app/dev.json").exists())


if __name__ == "__main__":
    unittest.main()
