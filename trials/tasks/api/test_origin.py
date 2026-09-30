"""Single-origin trial regressions; no listener, network, or Rust build is started."""

from contextlib import redirect_stderr
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from test_server import Running, server

ROOT = Path(__file__).resolve().parents[3]
ORIGIN = "http://127.0.0.1:8000"


class OriginTest(unittest.TestCase):
    def test_both_bindings_reach_the_same_origin_as_the_real_api_handler(self):
        api = Running(server.Options())
        status, _, body = api.request("GET", headers={"Origin": ORIGIN})
        self.assertEqual((status, body), (200, {"data": []}))
        for name in ["bindings.json", "bindings-alt.json"]:
            binding = json.loads((ROOT / "trials/tasks" / name).read_text())
            self.assertEqual(binding["api"], ORIGIN + "/api")
            self.assertEqual(binding["package"], "desen/tasks-trial")
        self.assertEqual(server.PORT, 8000)

    def test_a_busy_port_is_an_explicit_failure_without_trying_another_port(self):
        stderr = io.StringIO()
        with patch.object(server, "make_server", side_effect=OSError("address already in use")) as bind:
            with redirect_stderr(stderr):
                try:
                    result = server.main([])
                except OSError:
                    result = None
        self.assertEqual(result, 1)
        self.assertIn("cannot listen on 127.0.0.1:8000", stderr.getvalue())
        bind.assert_called_once()

    def web(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name) / "web"
        root.mkdir()
        (root / "index.html").write_bytes(b"<canvas></canvas>")
        (root / "desen.js").write_bytes(b"export const shell = true;")
        (root / "desen_shell_web.wasm").write_bytes(b"\0asm\x01\0\0\0")
        (root / "app.dsnpkg").write_bytes(b"DSNPKG1\n")
        (root / "bindings.json").write_text('{"api":"http://127.0.0.1:8000/api"}')
        options = server.Options()
        # Keeping the original constructor makes the regression run on its base.
        options.web_root = root
        return Running(options), root

    def test_one_handler_serves_web_bytes_and_api_without_another_listener(self):
        web, root = self.web()
        for path, name, mime in [
            ("/", "index.html", "text/html"),
            ("/desen.js?version=1", "desen.js", "javascript"),
            ("/desen_shell_web.wasm", "desen_shell_web.wasm", "application/wasm"),
            ("/app.dsnpkg", "app.dsnpkg", "application/octet-stream"),
            ("/bindings.json", "bindings.json", "application/json"),
        ]:
            status, headers, body = web.request("GET", path, raw=True)
            self.assertEqual(status, 200, path)
            self.assertEqual(body, (root / name).read_bytes(), path)
            self.assertIn(mime, headers["Content-Type"], path)
            self.assertEqual(headers["Cache-Control"], "no-store")
        self.assertEqual(web.request("POST", body={"title": "Same origin"}, headers={"Origin": ORIGIN})[0], 201)
        self.assertEqual(web.request("GET")[2]["data"][0]["title"], "Same origin")

    def test_head_and_outside_paths_cannot_read_or_list_the_prepared_folder(self):
        web, root = self.web()
        status, headers, body = web.request("HEAD", "/desen.js", raw=True)
        self.assertEqual((status, body), (200, b""))
        self.assertEqual(int(headers["Content-Length"]), len((root / "desen.js").read_bytes()))
        secret = root.parent / "secret.txt"
        secret.write_bytes(b"outside bytes")
        (root / "escape").symlink_to(secret)
        (root / ".private").write_bytes(b"hidden bytes")
        (root / "folder").mkdir()
        for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/escape", "/.private", "/folder", "/folder/", "/bad%ff"]:
            self.assertEqual(web.request("GET", path)[0], 404, path)
        self.assertEqual(web.request("GET", "/", headers={"Origin": "http://127.0.0.1:8001"})[0], 403)
        self.assertEqual(web.request("GET", "/", headers={"Host": "attacker.example:8000"})[0], 421)


    def head_refusal(self, path, headers, status):
        web, _ = self.web()
        wire = web.request("HEAD", path, headers=headers, wire_bytes=True)
        head, body = wire.split(b"\r\n\r\n", 1)
        self.assertTrue(head.startswith(f"HTTP/1.1 {status} ".encode()), head)
        self.assertEqual(body, b"", "HEAD must not send error bytes after its headers")
        get_status, get_headers, error = web.request("GET", path, headers=headers)
        self.assertEqual(get_status, status)
        self.assertTrue(int(get_headers["Content-Length"]) > 0)
        self.assertIsInstance(error["message"], str)

    def test_head_missing_file_has_no_body_on_the_wire(self):
        self.head_refusal("/missing.js", {}, 404)

    def test_head_bad_host_has_no_body_on_the_wire(self):
        self.head_refusal("/", {"Host": "attacker.example:8000"}, 421)

    def test_head_bad_origin_has_no_body_on_the_wire(self):
        self.head_refusal("/", {"Origin": "http://example.com"}, 403)


class PreparationTest(unittest.TestCase):
    def script(self, command, *, port="8000", flags=()):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        (root / "scripts").mkdir()
        shutil.copyfile(ROOT / "scripts/trial.sh", root / "scripts/trial.sh")
        (root / "crates/desen-shell-web/web").mkdir(parents=True)
        for name in ["index.html", "desen.js", "wire.js"]:
            (root / "crates/desen-shell-web/web" / name).write_text(name)
        shutil.copytree(ROOT / "trials/tasks", root / "trials/tasks")
        shutil.copytree(ROOT / "trials/editor.desen", root / "trials/editor.desen")
        (root / "designer output.dsnpkg").write_bytes(b"designer archive bytes including assets")
        prior = root / "target/trial-web/designed.previous"
        prior.mkdir(parents=True)
        (prior / "desen_shell_web.wasm").write_bytes(b"designer archive bytes")
        (root / "designer bindings.json").write_bytes(b'{"package":"acme/designed"}')
        bin_dir = root / "bin"
        bin_dir.mkdir()
        # The build process is stubbed, but all preparation and copy commands
        # run as written. An accidental listener command is captured, never run.
        cargo = bin_dir / "cargo"
        cargo.write_text('''#!/bin/sh
set -eu
mkdir -p "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release" "$CARGO_TARGET_DIR/release/examples"
printf 'wasm build bytes' > "$CARGO_TARGET_DIR/wasm32-unknown-unknown/release/desen_shell_web.wasm"
cat > "$CARGO_TARGET_DIR/release/examples/archive" <<'ARCHIVE'
#!/bin/sh
if [ "$1" = --inspect ]; then
  case "$(cat "$2")" in
    corrupt) exit 1 ;;
    playground) printf 'desen/playground\n' ;;
    *) printf 'acme/designed\n' ;;
  esac
  exit 0
fi
[ -f "$1/package.dsn" ] || exit 1
printf 'archive build bytes'
ARCHIVE
chmod +x "$CARGO_TARGET_DIR/release/examples/archive"
printf '%s\\n' "$*" >> build-calls
''')
        cargo.chmod(0o755)
        python = bin_dir / "python3"
        python.write_text("#!/bin/sh\nprintf '%s\\n' \"$*\" > listener-command\nexit 91\n")
        python.chmod(0o755)
        env = dict(os.environ, PORT=port, CARGO_TARGET_DIR="target/build output", PATH=str(bin_dir) + os.pathsep + os.environ["PATH"])
        result = subprocess.run(["sh", "scripts/trial.sh", command, *flags], cwd=root, env=env, capture_output=True, text=True)
        return result, root

    def test_prepare_builds_explicit_same_origin_assets_without_starting_a_listener(self):
        result, root = self.script("prepare")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("http://127.0.0.1:8000/?fallback=0&package=app.dsnpkg&bindings=bindings.json&wasm=desen_shell_web.wasm", result.stdout)
        self.assertFalse((root / "listener-command").exists())
        self.assertEqual((root / "target/trial-web/app.dsnpkg").read_bytes(), b"archive build bytes")
        self.assertEqual((root / "target/trial-web/desen_shell_web.wasm").read_bytes(), b"wasm build bytes")
        self.assertIn("-p desen-cli --example archive --release", (root / "build-calls").read_text())
        self.assertEqual((root / "crates/desen-shell-web/web/index.html").read_text(), "index.html")

    def test_alternative_preparation_keeps_the_backend_and_binding_choice_together(self):
        result, root = self.script("prepare", flags=("--alt", "--delay-ms", "800", "--fail-list"))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("bindings=bindings-alt.json", result.stdout)
        self.assertFalse((root / "listener-command").exists())
        binding = json.loads((root / "target/trial-web/bindings-alt.json").read_text())
        self.assertEqual(binding["api"], ORIGIN + "/api")
        self.assertEqual(binding["actions"]["createTask"]["errors"]["duplicate"], [400])

    def test_app_and_api_alias_dispatch_only_the_single_static_and_api_listener(self):
        for command in ["app", "api"]:
            result, root = self.script(command, flags=("--alt", "--delay-ms", "800", "--fail-list"))
            self.assertEqual(result.returncode, 91, result.stderr)
            self.assertEqual((root / "listener-command").read_text().strip(),
                             "-B trials/tasks/api/server.py --web-root target/trial-web --shape alt --delay-ms 800 --fail-list")

    def test_editor_preparation_uses_its_ordinary_design_without_tasks_bindings(self):
        result, root = self.script("prepare", flags=("--editor",))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn("bindings=", result.stdout)
        self.assertEqual((next((root / "target/trial-web").glob("editor.*")) / "app.dsnpkg").read_bytes(), b"archive build bytes")
        self.assertFalse((root / "listener-command").exists())

    def test_designed_preparation_preserves_the_exact_archive_and_explicit_binding(self):
        result, root = self.script("prepare", flags=("--designed", "designer output.dsnpkg", "--bindings", "designer bindings.json"))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((next(p for p in (root / "target/trial-web").glob("designed.*") if p.name != "designed.previous") / "app.dsnpkg").read_bytes(), (root / "designer output.dsnpkg").read_bytes())
        self.assertEqual((next(p for p in (root / "target/trial-web").glob("designed.*") if p.name != "designed.previous") / "bindings.json").read_bytes(), (root / "designer bindings.json").read_bytes())
        self.assertIn("bindings=bindings.json", result.stdout)
        self.assertFalse((root / "listener-command").exists())

    def test_archive_in_prior_output_is_preserved_even_when_named_like_the_wasm(self):
        result, root = self.script("prepare", flags=("--designed", "target/trial-web/designed.previous/desen_shell_web.wasm"))
        self.assertEqual(result.returncode, 0, result.stderr)
        prior = root / "target/trial-web/designed.previous/desen_shell_web.wasm"
        staging = next(p for p in (root / "target/trial-web").glob("designed.*") if p.name != "designed.previous")
        self.assertEqual(prior.read_bytes(), b"designer archive bytes")
        self.assertEqual((staging / "app.dsnpkg").read_bytes(), prior.read_bytes())

    def test_editor_and_designed_launch_only_the_same_port_listener(self):
        for command, flags, mode in [("editor", (), "editor"), ("designed", ("designer output.dsnpkg",), "designed")]:
            result, root = self.script(command, flags=flags)
            self.assertEqual(result.returncode, 91, result.stderr)
            staging = next(p for p in (root / "target/trial-web").glob(mode + ".*") if p.name != "designed.previous")
            self.assertEqual((root / "listener-command").read_text().strip(), f"-B trials/tasks/api/server.py --web-root {staging.relative_to(root)} --shape default --delay-ms 0")
            self.assertNotIn("bindings=", result.stdout)

    def test_other_ports_are_rejected_before_build_or_listener_commands(self):
        result, root = self.script("app", port="8001")
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn("only 127.0.0.1:8000", result.stderr)
        self.assertFalse((root / "build-calls").exists())
        self.assertFalse((root / "listener-command").exists())


if __name__ == "__main__":
    unittest.main()
