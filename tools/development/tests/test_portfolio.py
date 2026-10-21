"""Explicit independent application profiles compose without a source catalog."""

import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


spec = importlib.util.spec_from_file_location("portfolio", Path(__file__).resolve().parents[1] / "portfolio.py")
portfolio = importlib.util.module_from_spec(spec)
spec.loader.exec_module(portfolio)
BUILDER = """import json
from pathlib import Path
import sys
source, destination = map(Path, sys.argv[1:])
for item in source.rglob("*.md"):
    target = destination / item.relative_to(source).with_suffix(".json")
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(item.read_text(), ensure_ascii=False))
"""


class IndependentPortfolioTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name).resolve()
        self.site = self.root / "reference"
        (self.site / "desen.package").mkdir(parents=True)
        (self.site / "desen.package/package.dsn").write_text("package example/reference\n")
        (self.site / "local-bindings.json").write_text('{"api":"https://reference.test","actions":{"read":{}}}')
        (self.site / "articles/guide").mkdir(parents=True)
        (self.site / "articles/guide/start.md").write_text("# Hello\n\nDünya.\n")
        (self.site / "build-text.py").write_text(BUILDER)
        self.profile = {
            "port": 8084, "local_base_path": "/reference/", "bindings": "local-bindings.json",
            "content": {"source": "articles", "builder": "build-text.py", "mount": "/text/", "port": 8085},
        }
        (self.site / "deployment.json").write_text(json.dumps(self.profile))
        self.base = {"port": 8000, "processes": [["/installed/desen", "run", "--port", "8080"]],
                     "routes": [{"prefix": "/", "upstream": "http://127.0.0.1:8080", "preserve_host": True}]}
        self.output = self.root / "generated/launch.json"

    def configure(self):
        value = portfolio.compose(self.base, [self.site], Path("/installed/desen"))
        self.output.parent.mkdir(parents=True, exist_ok=True)
        self.output.write_text(json.dumps(value))
        return value

    def test_profile_content_is_built_and_mounted_on_the_shared_origin(self):
        config = self.configure()
        self.assertEqual(config["port"], 8000)
        server = next(command for command in config["processes"] if "http.server" in command)
        self.assertEqual(server[:7], [sys.executable, "-B", "-m", "http.server", "8085", "--bind", "127.0.0.1"])
        content_root = Path(server[server.index("--directory") + 1])
        self.assertEqual(json.loads((content_root / "text/guide/start.json").read_text()), "# Hello\n\nDünya.\n")
        self.assertIn({"prefix": "/text/", "upstream": "http://127.0.0.1:8085"}, config["routes"])
        self.assertIn({"prefix": "/reference/", "upstream": "http://127.0.0.1:8084", "preserve_host": True}, config["routes"])
        bound = json.loads((self.site / "target/development/bindings.json").read_text())
        self.assertEqual(bound["api"], "http://127.0.0.1:8000")
        self.assertIn("read", bound["actions"])
        self.assertEqual(config["routes"][-1]["prefix"], "/")
        self.assertEqual(len(self.base["processes"]), 1)

    def test_failed_content_build_does_not_write_a_launch_configuration(self):
        (self.site / "articles/guide/start.md").write_bytes(b"\xff")
        with self.assertRaises(subprocess.CalledProcessError):
            self.configure()
        self.assertFalse(self.output.exists())

    def test_profile_cannot_read_another_repositorys_bindings(self):
        self.profile["bindings"] = "../private.json"
        (self.root / "private.json").write_text('{"api":"https://private.test"}')
        (self.site / "deployment.json").write_text(json.dumps(self.profile))
        with self.assertRaisesRegex(ValueError, "application repository"):
            self.configure()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
