"""Missing prerequisites must stop the real gate before generators or builds."""

import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
GATE = Path(os.environ.get("DESEN_FRAMEWORK_GATE", ROOT / "scripts/check.sh"))


class FrameworkPreflight(unittest.TestCase):
    def test_missing_prerequisites_stop_before_building_or_installing(self):
        for absent in ("ios-targets", "rustfmt", "node-version", "python3"):
            with self.subTest(absent=absent), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                (root / "scripts").mkdir()
                (root / "npm/desen").mkdir(parents=True)
                shutil.copyfile(GATE, root / "scripts/check.sh")
                shutil.copyfile(ROOT / "scripts/preflight.py", root / "scripts/preflight.py")
                shutil.copyfile(ROOT / "rust-toolchain.toml", root / "rust-toolchain.toml")
                (root / "npm/desen/package.json").write_text(json.dumps({"engines": {"node": ">=22"}}))
                binaries = root / "bin"
                binaries.mkdir()

                def executable(name, content):
                    path = binaries / name
                    path.write_text("#!/bin/sh\n" + content)
                    path.chmod(0o755)

                executable("dirname", 'printf "%s\\n" "${1%/*}"\n')
                if absent != "python3":
                    executable("python3", f'''case "$*" in
  *scripts/preflight.py*) exec "{sys.executable}" "$@" ;;
  *) echo generator >> "$PROOF_ACTIVITY"; exit 0 ;;
esac
''')
                executable("cargo", 'echo build >> "$PROOF_ACTIVITY"; exit 1\n')
                executable("rustc", 'echo rustc\n')
                executable("node", 'echo v' + ("20.0.0" if absent == "node-version" else "22.0.0") + '\n')
                targets = "wasm32-unknown-unknown"
                if absent != "ios-targets":
                    targets += "\naarch64-apple-ios-sim\naarch64-apple-ios"
                components = "clippy-aarch64-apple-darwin"
                if absent != "rustfmt":
                    components += "\nrustfmt-aarch64-apple-darwin"
                executable("rustup", f'''[ "$RUSTUP_AUTO_INSTALL" = 0 ] || exit 90
case "$1 $2" in
  "run "*) echo 'rustc 1.90.0' ;;
  "target list") printf '%s\\n' '{targets}' ;;
  "component list") printf '%s\\n' '{components}' ;;
  *) echo install >> "$PROOF_ACTIVITY"; exit 91 ;;
esac
''')
                activity = root / "activity"
                result = subprocess.run(["/bin/sh", str(root / "scripts/check.sh")],
                                        env=dict(os.environ, PATH=str(binaries), PROOF_ACTIVITY=str(activity)),
                                        capture_output=True, text=True)
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertIn("preflight:", result.stderr)
                self.assertFalse(activity.exists(), activity.read_text() if activity.exists() else "")
                if absent == "ios-targets":
                    self.assertIn("aarch64-apple-ios-sim", result.stderr)
                    self.assertIn("aarch64-apple-ios", result.stderr)


if __name__ == "__main__":
    unittest.main()
