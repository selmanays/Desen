#!/bin/sh
# The web shell and optional Tasks API share 127.0.0.1:8000.
# prepare builds files without starting a listener.
set -eu
cd "$(dirname "$0")/.."

usage() {
  echo "usage: scripts/trial.sh prepare [--editor | --designed ARCHIVE] | app | api | editor | designed ARCHIVE [--bindings FILE] [--alt] [--delay-ms N] [--fail-list]" >&2
  exit 2
}

[ $# -ge 1 ] || usage
command="$1"
shift
mode=app
archive=
binding_file=
case "$command" in
  prepare | app | api) ;;
  editor) mode=editor ;;
  designed)
    mode=designed
    [ $# -ge 1 ] || usage
    archive="$1"
    shift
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
    --editor) [ "$command" = prepare ] || usage; mode=editor ;;
    --designed)
      [ "$command" = prepare ] || usage
      shift
      [ $# -gt 0 ] || usage
      mode=designed
      archive="$1"
      ;;
    --bindings)
      shift
      [ $# -gt 0 ] || usage
      binding_file="$1"
      ;;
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
if [ "$mode" = designed ]; then
  [ -f "$archive" ] || { echo "trial.sh: archive file not found: $archive" >&2; exit 1; }
fi
if [ -n "$binding_file" ]; then
  [ "$mode" = designed ] || usage
  [ -f "$binding_file" ] || { echo "trial.sh: bindings file not found: $binding_file" >&2; exit 1; }
fi

cargo build -p desen-shell-web --target wasm32-unknown-unknown --release
cargo build -p desen-cli --example archive --release
build_root="${CARGO_TARGET_DIR:-target}"
# A designed archive is checked before touching the prepared web files.
if [ "$mode" = designed ]; then
  identity="$("$build_root/release/examples/archive" --inspect "$archive")"
  if [ "$identity" = desen/playground ]; then
    echo "trial.sh: designed trials must use a separate package identity" >&2
    exit 1
  fi
fi
web_root=target/trial-web
mkdir -p "$web_root"
# Fresh staging cannot overwrite an archive or binding from an older run.
[ "$mode" = app ] || web_root="$(mktemp -d "$web_root/$mode.XXXXXXXX")"
cp crates/desen-shell-web/web/*.js crates/desen-shell-web/web/index.html "$web_root/"
cp "$build_root/wasm32-unknown-unknown/release/desen_shell_web.wasm" "$web_root/"
bindings_query=
case "$mode" in
  app)
    cp trials/tasks/bindings.json trials/tasks/bindings-alt.json "$web_root/"
    bindings=bindings.json
    [ "$shape" != alt ] || bindings=bindings-alt.json
    bindings_query="&bindings=$bindings"
    "$build_root/release/examples/archive" trials/tasks/tasks.desen > "$web_root/app.dsnpkg"
    ;;
  editor)
    "$build_root/release/examples/archive" trials/editor.desen > "$web_root/app.dsnpkg"
    ;;
  designed)
    # Preserve every designer byte; never merge with the Tasks answer key.
    cmp -s "$archive" "$web_root/app.dsnpkg" || cp "$archive" "$web_root/app.dsnpkg"
    if [ -n "$binding_file" ]; then
      cmp -s "$binding_file" "$web_root/bindings.json" || cp "$binding_file" "$web_root/bindings.json"
      bindings_query="&bindings=bindings.json"
    fi
    ;;
esac

echo "open http://127.0.0.1:8000/?fallback=0&package=app.dsnpkg$bindings_query&wasm=desen_shell_web.wasm"
[ "$command" != prepare ] || exit 0
exec python3 -B trials/tasks/api/server.py --web-root "$web_root" --shape "$shape" --delay-ms "$delay" ${fail_list:+"$fail_list"}
