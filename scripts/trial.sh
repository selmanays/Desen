#!/bin/sh
# One Tasks trial origin: the web shell and API both use 127.0.0.1:8000.
# prepare builds isolated files without starting a listener; app serves them.
# The existing playground's browser state must be backed up before app runs.
set -eu
cd "$(dirname "$0")/.."

usage() {
  echo "usage: scripts/trial.sh prepare | app | api [--alt] [--delay-ms N] [--fail-list] [--shape default|alt]" >&2
  exit 2
}

[ $# -ge 1 ] || usage
command="$1"
shift
case "$command" in
  prepare | app | api) ;;
  editor | designed)
    echo "trial.sh: $command is not available yet; future trials also use port 8000" >&2
    exit 1
    ;;
  *) usage ;;
esac
if [ "${PORT:-8000}" != 8000 ]; then
  echo "trial.sh: the trial uses only 127.0.0.1:8000; PORT must be 8000" >&2
  exit 2
fi
shape=default
delay=0
fail_list=
while [ $# -gt 0 ]; do
  case "$1" in
    --alt) shape=alt ;;
    --shape)
      shift
      [ $# -gt 0 ] || usage
      case "$1" in default | alt) shape="$1" ;; *) usage ;; esac
      ;;
    --delay-ms)
      shift
      [ $# -gt 0 ] || usage
      case "$1" in '' | *[!0-9]*) usage ;; *) delay="$1" ;; esac
      ;;
    --fail-list) fail_list=--fail-list ;;
    *) usage ;;
  esac
  shift
done
bindings=bindings.json
[ "$shape" != alt ] || bindings=bindings-alt.json

# Use the ordinary archive implementation; the demo server only serves bytes.
cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
cargo build -p desen-cli --example archive --release
build_root="${CARGO_TARGET_DIR:-target}"
rm -rf target/trial-web
mkdir -p target/trial-web
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html target/trial-web/
cp "$build_root/wasm32-unknown-unknown/release/desen_shell_web.wasm" target/trial-web/
cp trials/tasks/bindings.json trials/tasks/bindings-alt.json target/trial-web/
"$build_root/release/examples/archive" trials/tasks/tasks.desen > target/trial-web/app.dsnpkg

echo "open http://127.0.0.1:8000/?fallback=0&package=app.dsnpkg&bindings=$bindings&wasm=desen_shell_web.wasm"
[ "$command" != prepare ] || exit 0
# api is a compatibility alias for the same listener, including its web files.
exec python3 -B trials/tasks/api/server.py --web-root target/trial-web --shape "$shape" --delay-ms "$delay" ${fail_list:+"$fail_list"}
