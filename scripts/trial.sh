#!/bin/sh
# Runs the Desen App version 2 Tasks trial (app/docs/version-2.md):
#
#   scripts/trial.sh tasks [--alt]   the answer key on http://127.0.0.1:8000/
#   scripts/trial.sh api [flags]   the local API on http://127.0.0.1:8787/api
#                                  (flags: --delay-ms N, --fail-list, --shape alt)
#   scripts/trial.sh editor        the trial editor (reserved, stage H3)
#   scripts/trial.sh designed      the designer's app (reserved, stage H4)
#
# The web shell is built into target/trial-web/. UI checks use port 8000.
# The edited design is held in memory; the last-good archive cache holds
# a source package. Pages open with ?fallback=0, so a package that fails to load
# shows its diagnostics instead of an older archive running.
#
# Bindings reach the page through its address (?bindings=bindings.json, or
# bindings-alt.json with --alt for the swap test), like ?package=. The web
# shell reads that parameter from stage A1 on; until then the app page
# shows the R7403s of data.binding, invoke and reload.
set -eu
cd "$(dirname "$0")/.."

usage() {
  echo "usage: scripts/trial.sh tasks [--alt] | api [--delay-ms N] [--fail-list] [--shape alt] | editor | designed" >&2
  exit 2
}

# The same default UI port as app/scripts/web.sh.
port_for() {
  port="${PORT:-8000}"
  case "$port" in
    '' | *[!0-9]*) echo "trial.sh: PORT must be a number, not '$port'" >&2; exit 2 ;;
  esac
}

# Builds the engine and copies the page, the module and both bindings files
# into a fresh target/trial-web/.
build_web() {
  cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
  cargo build -p desen-cli --release
  rm -rf target/trial-web
  mkdir -p target/trial-web
  cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html target/trial-web/
  cp target/wasm32-unknown-unknown/release/desen_shell_web.wasm target/trial-web/
  cp trials/tasks/bindings.json trials/tasks/bindings-alt.json target/trial-web/
}

[ $# -ge 1 ] || usage
command="$1"
shift
case "$command" in
  tasks)
    bindings=bindings.json
    case "${1:-}" in
      '') ;;
      --alt) bindings=bindings-alt.json; shift ;;
      *) usage ;;
    esac
    [ $# -eq 0 ] || usage
    port_for
    build_web
    echo "open http://127.0.0.1:$port/?fallback=0&bindings=$bindings"
    exec target/release/desen serve --port "$port" --package trials/tasks/tasks.desen target/trial-web
    ;;
  api)
    if [ -n "${PORT:-}" ] && [ "$PORT" != 8787 ]; then
      echo "trial.sh: the API always listens on 127.0.0.1:8787" >&2
      exit 2
    fi
    exec python3 -B trials/tasks/api/server.py "$@"
    ;;
  editor)
    echo "trial.sh: the trial editor is not available yet (stage H3)" >&2
    exit 1
    ;;
  designed)
    echo "trial.sh: the designer's app is not available yet (stage H4)" >&2
    exit 1
    ;;
  *)
    usage
    ;;
esac
