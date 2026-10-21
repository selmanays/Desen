import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


APP = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("site_runtime", APP / "scripts/runtime.py")
runtime = importlib.util.module_from_spec(spec)
spec.loader.exec_module(runtime)


class RuntimeTests(unittest.TestCase):
    def fixture(self, root):
        (root / "desen.package").mkdir()
        (root / "desen.package/package.dsn").write_text("desen 1\n")
        (root / "articles/guide").mkdir(parents=True)
        (root / "articles/guide/start.md").write_text("# Hello\n\nDünya.\n")
        shutil.copyfile(APP / "scripts/content.py", root / "build-text.py")
        bindings = {"api": "https://example.test", "actions": {"read": {"get": "/text/{id}.json"}}}
        (root / "site-bindings.json").write_text(json.dumps(bindings))
        profile = {"port": 8084, "local_base_path": "/reference/", "bindings": "site-bindings.json",
                   "content": {"source": "articles", "builder": "build-text.py", "mount": "/text/", "port": 8085}}
        (root / "deployment.json").write_text(json.dumps(profile))
        return bindings

    def test_own_profile_prepares_json_content_and_one_origin_without_parent_sources(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            original = self.fixture(root)
            before = (root / "site-bindings.json").read_bytes()
            path, config, address = runtime.prepare(root, sys.executable)
            self.assertEqual(address, "http://127.0.0.1:8000/reference/")
            self.assertEqual(config["port"], 8000)
            self.assertEqual(json.loads(path.read_text()), config)
            self.assertEqual(json.loads((root / "site-bindings.json").read_text()), original)
            self.assertEqual((root / "site-bindings.json").read_bytes(), before)
            self.assertEqual(config["processes"][0][0], str(Path(sys.executable).resolve()))
            self.assertIn(str(root / "desen.package"), config["processes"][0])
            self.assertIn({"prefix": "/text/", "upstream": "http://127.0.0.1:8085"}, config["routes"])
            response = root / "target/development/content/text/guide/start.json"
            self.assertEqual(json.loads(response.read_text()), "# Hello\n\nDünya.\n")
            local = json.loads((root / "target/development/bindings.json").read_text())
            self.assertEqual(local["api"], "http://127.0.0.1:8000")
            self.assertEqual(local["actions"], original["actions"])

    def test_invalid_content_refuses_launch_configuration_and_preserves_developer_bindings(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            original = self.fixture(root)
            before = (root / "site-bindings.json").read_bytes()
            (root / "articles/guide/start.md").write_bytes(b"\xff")
            with self.assertRaises(subprocess.CalledProcessError):
                runtime.prepare(root, sys.executable)
            self.assertFalse((root / "target/development/runtime.json").exists())
            self.assertEqual(json.loads((root / "site-bindings.json").read_text()), original)
            self.assertEqual((root / "site-bindings.json").read_bytes(), before)
