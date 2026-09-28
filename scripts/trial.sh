#!/bin/sh
# Runs the MVP 2 Tasks trial (docs/mvp-2.md), isolated from the playground:
#
#   scripts/trial.sh app [--alt]   the answer key on http://127.0.0.1:8001/
#   scripts/trial.sh api [flags]   the local API on http://127.0.0.1:8787/api
#                                  (flags: --delay-ms N, --fail-list, --shape alt)
#   scripts/trial.sh editor        :8002, the trial editor (reserved, stage H3)
#   scripts/trial.sh designed      :8003, the designer's app (reserved, stage H4)
#
# The web shell is built into target/trial-web/ and never into crates/desen-shell-web/web/, so the
# playground's files stay as they are. Each port is its own origin: its own
# localStorage and its own last-good archive cache. Port 8000 (the
# playground, with the founder's stored design) is refused, also through
# PORT=... . Pages open with ?fallback=0, so a package that fails to load
# shows its diagnostics instead of an older archive running.
#
# Bindings reach the page through its address (?bindings=bindings.json, or
# bindings-alt.json with --alt for the swap test), like ?package=. The web
# shell reads that parameter from stage A1 on; until then the app page
# shows the R7403s of data.binding, invoke and reload.
set -eu
cd "$(dirname "$0")/.."

usage() {
  echo "usage: scripts/trial.sh app [--alt] | api [--delay-ms N] [--fail-list] [--shape alt] | editor | designed" >&2
  exit 2
}

# The port of a web page: PORT if set, else the subcommand's own; never 8000.
port_for() {
  port="${PORT:-$1}"
  case "$port" in
    '' | *[!0-9]*) echo "trial.sh: PORT must be a number, not '$port'" >&2; exit 2 ;;
  esac
  if [ "$port" -eq 8000 ]; then
    echo "trial.sh: port 8000 belongs to the playground and its stored design; the trial never uses it" >&2
    exit 2
  fi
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
  app)
    bindings=bindings.json
    case "${1:-}" in
      '') ;;
      --alt) bindings=bindings-alt.json; shift ;;
      *) usage ;;
    esac
    [ $# -eq 0 ] || usage
    port_for 8001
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
    port_for 8002
    echo "trial.sh: the trial editor on :$port is not available yet (stage H3)" >&2
    exit 1
    ;;
  designed)
    port_for 8003
    echo "trial.sh: the designer's app on :$port is not available yet (stage H4)" >&2
    exit 1
    ;;
  *)
    usage
    ;;
esac
