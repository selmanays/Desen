#!/usr/bin/env python3
"""Run each explicitly owned repository's independent development-version guard."""

from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]


def owners(root):
    yield root
    applications = root / "apps"
    if not applications.exists():
        return
    for application in sorted(applications.iterdir()):
        if not application.is_dir() or application.is_symlink():
            continue
        if application.name == "trials":
            candidates = sorted(application.iterdir())
        else:
            candidates = [application]
        for candidate in candidates:
            if candidate.is_dir() and not candidate.is_symlink() and any((candidate / marker).exists() for marker in ["Cargo.toml", "desen.package", "tasks.desen", "deployment.json"]):
                yield candidate


def main():
    source = (ROOT / "scripts/check-versions.py").read_bytes()
    for owner in owners(ROOT):
        guard = owner / "scripts/check-versions.py"
        if not guard.is_file() or guard.read_bytes() != source:
            print(f"versions: missing or divergent local guard: {guard}", file=sys.stderr)
            return 1
        result = subprocess.run([sys.executable, "-B", str(guard), "--root", str(owner)])
        if result.returncode:
            return result.returncode
    return 0


if __name__ == "__main__":
    sys.exit(main())
