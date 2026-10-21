#!/bin/sh
# Pull explicitly supplied applications and register their developer builds.
set -eu
release=${1:?usage: prepare.sh RELEASE APPLICATION_DIR...}
shift
test "$#" -gt 0 || { echo 'supply one or more application repository directories' >&2; exit 2; }
root=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
test -x "$release/bin/desen"
test -d "$release/web"
for application do
  application=$(CDPATH= cd -- "$application" && pwd)
  profile=$(python3 - "$root" "$application" <<'PYCONFIG'
import importlib.util,sys
import re
from pathlib import Path
root=Path(sys.argv[1]);spec=importlib.util.spec_from_file_location("deployment",root/"tools/deployment/bindings.py")
module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module)
_, profile=module.application(sys.argv[2])
if not re.fullmatch(r'[A-Za-z0-9_-]+', profile['name']):
    raise ValueError('deployment profile needs a simple local name')
print(profile["package"]);print(profile["origin"]);print(profile["port"]);print(profile["base_path"])
print(profile["name"])
PYCONFIG
)
  identity=$(printf '%s\n' "$profile" | sed -n '1p')
  origin=$(printf '%s\n' "$profile" | sed -n '2p')
  port=$(printf '%s\n' "$profile" | sed -n '3p')
  base=$(printf '%s\n' "$profile" | sed -n '4p')
  kind=$(printf '%s\n' "$profile" | sed -n '5p')
  mkdir -p "$release/$kind"
  chown desen:desen "$release/$kind"
  runuser -u desen -- sh -c 'cd "$1"; "$2" pull "$3" --registry https://desen.run/ --package desen.package' \
    sh "$release/$kind" "$release/bin/desen" "$identity"
  python3 "$root/tools/deployment/bindings.py" "$application" "$release/$kind/bindings.json" --origin "$origin"
  printf 'PORT=%s\nORIGIN=%s\nBASE_PATH=%s\n' "$port" "$origin" "$base" > "$release/$kind/runtime.env"
  chown -R desen:desen "$release/$kind"
  runuser -u desen -- "$release/bin/desen" check "$release/$kind/desen.package"
  runuser -u desen -- sh -c 'cd "$1"; DESEN_REGISTRY_TOKEN=$(cat /srv/desen/services/registry/.private/registry-token); export DESEN_REGISTRY_TOKEN; exec "$2" register --registry https://desen.run/ --package desen.package --bindings bindings.json' \
    sh "$release/$kind" "$release/bin/desen"
done
