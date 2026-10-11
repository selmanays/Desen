#!/bin/sh
# Pull published designs and register ordinary developer builds in a release.
set -eu
release=${1:?usage: prepare.sh RELEASE [app run docs]}
shift
if [ "$#" -eq 0 ]; then set -- app run docs; fi
root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
test -x "$release/bin/desen"
test -d "$release/web"
for kind do
  case "$kind" in
    app) identity=desen/playground; origin=https://desen.app; port=8080; base=/ ;;
    run) identity=desen/run-site; origin=https://desen.run; port=8082; base=/ ;;
    docs) identity=desen/run-docs; origin=https://desen.run; port=8084; base=/docs/ ;;
    *) echo 'unknown deployment component' >&2; exit 2 ;;
  esac
  mkdir -p "$release/$kind"
  chown desen:desen "$release/$kind"
  runuser -u desen -- sh -c 'cd "$1"; "$2" pull "$3" --registry https://desen.run/ --package desen.package' \
    sh "$release/$kind" "$release/bin/desen" "$identity"
  python3 "$root/tools/deployment/bindings.py" "$kind" "$release/$kind/bindings.json" --origin "$origin"
  printf 'PORT=%s\nORIGIN=%s\nBASE_PATH=%s\n' "$port" "$origin" "$base" > "$release/$kind/runtime.env"
  chown -R desen:desen "$release/$kind"
  runuser -u desen -- "$release/bin/desen" check "$release/$kind/desen.package"
  runuser -u desen -- sh -c 'cd "$1"; DESEN_REGISTRY_TOKEN=$(cat /srv/desen/private/registry-token); export DESEN_REGISTRY_TOKEN; exec "$2" register --registry https://desen.run/ --package desen.package --bindings bindings.json' \
    sh "$release/$kind" "$release/bin/desen"
done
