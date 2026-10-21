"""Preserve the archived shared-checkout guard's policy using isolated Git fixtures."""

import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[3]
GUARD = Path(os.environ.get("DESEN_TRIAL_GUARD_SOURCE", ROOT / "docs/archive/legacy-trial-guard.sh"))


def source_checks():
    source = GUARD.read_text()
    constants = source[source.index("PROTECTED_DIRS="):source.index("\nif [ $#")]
    failures = source[source.index("failures=0"):source.index("made_work=false")]
    protected = source[source.index("# 1. Protected files."):source.index("# The web shell's page code")]
    manifests = source[source.index("# 2. No trial package"):source.index("# Names what differs")]
    return "set -eu\nbase=$1\nhead=$2\n" + constants + failures + protected + manifests + '\nexit "$failures"\n'


class TrialGuardTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.git("init", "--quiet")

    def git(self, *args):
        environment = dict(os.environ, GIT_AUTHOR_NAME="Desen guard test",
                           GIT_AUTHOR_EMAIL="guard@example.invalid", GIT_COMMITTER_NAME="Desen guard test",
                           GIT_COMMITTER_EMAIL="guard@example.invalid")
        return subprocess.run(["git", "-c", "commit.gpgsign=false", *args], cwd=self.root,
                              env=environment, capture_output=True, text=True, check=True).stdout.strip()

    def copy_source(self, relative):
        target = self.root / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        # Only paths and committed changes matter to this historical policy.
        # Reading a live application would couple framework tooling to its source.
        if target.suffix == ".dsn":
            content = b"package example/release-card\nversion 1.0.0\n"
        elif target.suffix == ".sh":
            content = b"#!/bin/sh\nexit 0\n"
        else:
            content = b"fn fixture() {}\n"
        target.write_bytes(content)
        return target

    def commit(self):
        self.git("add", "--all")
        self.git("commit", "--quiet", "-m", "Guard source fixture")
        return self.git("rev-parse", "HEAD")

    def check(self, base, head):
        # Execute the original shell checks without the unrelated Cargo/worktree stages.
        return subprocess.run(["sh", "-c", source_checks(), "trial-guard-checks", base, head],
                              cwd=self.root, capture_output=True, text=True)

    def test_backend_change_is_allowed_but_published_design_is_protected(self):
        backend = self.copy_source("apps/desen-app/src/main.rs")
        design = self.copy_source("apps/desen-app/desen.package/package.dsn")
        base = self.commit()
        backend.write_bytes(backend.read_bytes() + b"\n// Backend-only fixture change.\n")
        backend_commit = self.commit()
        result = self.check(base, backend_commit)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        design.write_bytes(design.read_bytes() + b"\n// Consumer design fixture change.\n")
        result = self.check(base, self.commit())
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("apps/desen-app/desen.package/package.dsn", result.stdout)

    def test_launcher_model_and_native_sources_remain_protected(self):
        paths = ["apps/desen-app/scripts/web.sh",
                 "apps/desen-app/tests/acceptance/tests/model/playground.rs",
                 "apps/desen-app/tests/acceptance/tests/model/expressions.rs",
                 "apps/desen-app/tests/acceptance/tests/model/canvas.rs",
                 "apps/desen-app/tests/acceptance/native/smoke.rs",
                 "apps/desen-app/tests/acceptance/native/ios_smoke.rs"]
        sources = [self.copy_source(path) for path in paths]
        previous = self.commit()
        for path, source in zip(paths, sources):
            with self.subTest(path=path):
                source.write_bytes(source.read_bytes() + b"\n")
                current = self.commit()
                result = self.check(previous, current)
                self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn(path, result.stdout)
                previous = current

    def test_trial_manifest_scan_rejects_the_app_identity(self):
        manifest = self.copy_source("apps/trials/release-card/desen.package/package.dsn")
        original = manifest.read_text()
        base = self.commit()
        manifest.write_text(re.sub(r"(?m)^package\s+\S+", "package desen/playground-trial", original))
        result = self.check(base, self.commit())
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        manifest.write_text(re.sub(r"(?m)^package\s+\S+", "package desen/playground // reserved identity", original))
        result = self.check(base, self.commit())
        self.assertNotEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertIn("apps/trials/release-card/desen.package/package.dsn declares the id desen/playground",
                      result.stdout)


if __name__ == "__main__":
    unittest.main()
