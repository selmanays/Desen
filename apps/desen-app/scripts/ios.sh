#!/bin/sh
# Runs Desen App in the general iOS shell, bundled by desen-bundle.
#
#   sh apps/desen-app/scripts/ios.sh [--bindings <file>] [--registry <url>]
#       the booted simulator: an ad hoc bundle with the local development
#       bindings ($target_root/desen-app/bindings.json unless given) that asks the 8000
#       registry (unless given) for its release; installed and launched.
#   sh apps/desen-app/scripts/ios.sh --device <udid> --bindings <file> [--registry <url>] [--sign <identity> --profile <file>]
#       a device build with the developer's bindings, which name addresses
#       the device reaches. With --sign and --profile (the profile must list
#       the device) it is signed and installable; without them it is an
#       unsigned intermediate that no device installs. Installing is the
#       developer's step.
#
# Options that do not fit the build asked are refused before anything builds.
set -eu
app=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
python3 -B "$app/scripts/bootstrap-sdk.py" --verify
source_root=$(python3 "$app/scripts/paths.py" source)
target_root=$(python3 "$app/scripts/paths.py" target)
export CARGO_TARGET_DIR="$target_root"
device=""; identity=""; profile=""; registry=""; bindings=""
while [ $# -gt 0 ]; do
  case "$1" in
    --device|--sign|--profile|--registry|--bindings)
      [ $# -ge 2 ] || { echo "ios.sh: $1 needs a value" >&2; exit 2; }
      case "$1" in
        --device) device=$2 ;;
        --sign) identity=$2 ;;
        --profile) profile=$2 ;;
        --registry) registry=$2 ;;
        --bindings) bindings=$2 ;;
      esac
      shift 2 ;;
    *) echo "ios.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
if [ -z "$device" ]; then
  if [ -n "$identity" ] || [ -n "$profile" ]; then
    echo "ios.sh: --sign and --profile are for a device build (--device); the simulator build is ad hoc" >&2
    exit 2
  fi
else
  if [ -z "$bindings" ]; then
    echo "ios.sh: a device build needs --bindings <file> naming addresses the device reaches" >&2
    exit 2
  fi
  if { [ -n "$identity" ] && [ -z "$profile" ]; } || { [ -z "$identity" ] && [ -n "$profile" ]; }; then
    echo "ios.sh: a signed device build needs both --sign <identity> and --profile <file>" >&2
    exit 2
  fi
  if [ "$identity" = "-" ]; then
    echo "ios.sh: a device build is signed with an identity and its profile, not ad hoc (--sign -)" >&2
    exit 2
  fi
  if [ -n "$profile" ] && [ ! -f "$profile" ]; then
    echo "ios.sh: no provisioning profile $profile" >&2
    exit 2
  fi
fi
if [ -n "$bindings" ] && [ ! -f "$bindings" ]; then
  echo "ios.sh: no bindings file $bindings" >&2
  exit 2
fi
if [ -n "$bindings" ]; then
  bindings=$(python3 -c 'from pathlib import Path; import sys; print(Path(sys.argv[1]).resolve())' "$bindings")
fi
if [ -n "$profile" ]; then
  profile=$(python3 -c 'from pathlib import Path; import sys; print(Path(sys.argv[1]).resolve())' "$profile")
fi
cd "$source_root"
cargo build --offline --locked --release -p desen-bundle
if [ -z "$device" ]; then
  if [ -z "$bindings" ]; then
    python3 "$app/scripts/dev-config.py"
    bindings="$target_root/desen-app/bindings.json"
  fi
  cargo build --offline --locked --release -p desen-shell-ios --target aarch64-apple-ios-sim
  out="$target_root"/ios-app/simulator/Desen.app
  mkdir -p "$(dirname "$out")"
  "$target_root/release/desen-bundle" --platform ios-simulator --shell "$target_root/aarch64-apple-ios-sim/release/desen-shell-ios" \
    --package "$app/desen.package" --bindings "$bindings" \
    --registry "${registry:-http://127.0.0.1:8000/}" --local-network \
    --id run.desen.app --name Desen --sign - --out "$out"
  xcrun simctl install booted "$out"
  exec xcrun simctl launch --console-pty booted run.desen.app
fi
cargo build --offline --locked --release -p desen-shell-ios --target aarch64-apple-ios
set -- --platform ios --shell "$target_root/aarch64-apple-ios/release/desen-shell-ios" \
  --package "$app/desen.package" --bindings "$bindings" --id run.desen.app --name Desen
if [ -n "$registry" ]; then
  set -- "$@" --registry "$registry"
fi
if [ -z "$identity" ]; then
  out="$target_root"/ios-app/device-unsigned/Desen.app
  mkdir -p "$(dirname "$out")"
  "$target_root/release/desen-bundle" "$@" --out "$out"
  echo "built $out: an unsigned intermediate; no device installs it. Sign with --sign <identity> --profile <file>."
else
  out="$target_root"/ios-app/device/Desen.app
  mkdir -p "$(dirname "$out")"
  "$target_root/release/desen-bundle" "$@" --sign "$identity" --profile "$profile" --device "$device" --out "$out"
  echo "built $out, signed for the device; install it with: xcrun devicectl device install app --device <udid> $out"
fi
