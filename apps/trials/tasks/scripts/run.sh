#!/bin/sh
# Run this trial with the installed Desen runtime or its own local API.
set -eu
trial=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
usage() {
  echo "usage: scripts/run.sh tasks [--alt] | api [--delay-ms N] [--fail-list] [--shape alt] | editor | designed" >&2
  exit 2
}
[ "$#" -ge 1 ] || usage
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
    [ "$#" -eq 0 ] || usage
    port=${PORT:-8000}
    case "$port" in
      '' | *[!0-9]*) echo "run.sh: PORT must be a number, not '$port'" >&2; exit 2 ;;
    esac
    echo "open http://127.0.0.1:$port/?fallback=0"
    exec "${DESEN_CLI:-desen}" run --port "$port" --package "$trial/tasks.desen" --bindings "$trial/$bindings"
    ;;
  api)
    if [ -n "${PORT:-}" ] && [ "$PORT" != 8787 ]; then
      echo "run.sh: the API always listens on 127.0.0.1:8787" >&2
      exit 2
    fi
    exec python3 -B "$trial/api/server.py" "$@"
    ;;
  editor)
    echo "run.sh: the trial editor is not available yet (stage H3)" >&2
    exit 1
    ;;
  designed)
    echo "run.sh: the designer's app is not available yet (stage H4)" >&2
    exit 1
    ;;
  *) usage ;;
esac
