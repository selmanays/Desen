"""Source owners must not offer runtime data or recovery copies to Git."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[3]


class OwnerGitTests(unittest.TestCase):
    def test_git_add_excludes_owner_data_but_keeps_source(self):
        owners = ("apps/desen-app", "services/registry", "tools/distribution")
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            env = dict(os.environ, GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
            def run(*args):
                return subprocess.check_output(
                    ["git", "-c", "core.excludesFile=" + os.devnull, "-C", str(root), *args],
                    env=env, stderr=subprocess.DEVNULL, text=True)
            run("init", "--quiet")
            (root / ".gitignore").write_bytes((ROOT / ".gitignore").read_bytes())
            private_files = [".private/recovery/original", ".playwright-mcp/session.log"]
            source_files = []
            for owner in owners:
                directory = root / owner
                directory.mkdir(parents=True)
                (directory / ".gitignore").write_bytes((ROOT / owner / ".gitignore").read_bytes())
                private_files.extend((owner + "/.private/recovery/original",
                                      owner + "/storage/saved-project"))
                source_files.append(owner + "/source.py")
            for relative in private_files + source_files:
                path = root / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text("fixture\n")
            candidates = set(run("ls-files", "--others", "--exclude-standard").splitlines())
            self.assertEqual(candidates.intersection(private_files), set())
            self.assertTrue(set(source_files).issubset(candidates))


if __name__ == "__main__":
    unittest.main()
