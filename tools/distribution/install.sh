#!/bin/sh
# Download one explicitly selected release; never change the user's shell files.
set -eu
fail() { printf 'desen install: %s\n' "$*" >&2; exit 1; }
usage() { echo 'usage: sh install.sh --version VERSION [--server HTTPS_URL] [--prefix ABSOLUTE_DIR]'; }
version= server=https://desen.run prefix=${HOME:?HOME is required}/.local
seen_version= seen_server= seen_prefix=
while [ "$#" -gt 0 ]; do
  option=$1; shift
  case "$option" in
    --help) usage; exit 0;;
    --version|--server|--prefix)
      [ "$#" -gt 0 ] && [ -n "$1" ] || fail "$option needs a value"
      case "$1" in --*) fail "$option needs a value";; esac
      case "$option" in
        --version) [ -z "$seen_version" ] || fail '--version may be given once'; version=$1; seen_version=1;;
        --server) [ -z "$seen_server" ] || fail '--server may be given once'; server=$1; seen_server=1;;
        --prefix) [ -z "$seen_prefix" ] || fail '--prefix may be given once'; prefix=$1; seen_prefix=1;;
      esac
      shift;;
    *) fail "unknown option $option";;
  esac
done
[ -n "$version" ] || fail 'choose an explicit release with --version'
printf '%s\n' "$version" | LC_ALL=C awk '
  /^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$/ {
    split($0, halves, "-"); split(halves[1], numbers, ".");
    for (i = 1; i <= 3; i++) if (numbers[i] ~ /^0[0-9]/) exit 1;
    suffix = substr($0, length(halves[1]) + 2); n = split(suffix, parts, ".");
    for (i = 1; i <= n; i++) if (parts[i] ~ /^0[0-9]+$/) exit 1;
    good = 1; }
  END { if (!good) exit 1; }' || fail 'invalid release version'
product=${version%%-*}
server=${server%/}
printf '%s\n' "$server" | LC_ALL=C awk '
  /^https:\/\/[A-Za-z0-9.-]+(:[0-9]+)?(\/[A-Za-z0-9._~-]+)*$/ { good = 1 }
  /^http:\/\/(127\.0\.0\.1|localhost|\[::1\])(:[0-9]+)?(\/[A-Za-z0-9._~-]+)*$/ { good = 1 }
  END { if (!good) exit 1 }' || fail 'server must use HTTPS or loopback HTTP, without credentials, query or fragment'
protocol=${server%%:*}
case "$prefix" in /*) ;; *) fail 'prefix must be an absolute directory';; esac
case "$prefix" in *'
'*|*/../*|*/./*|*/..|*/.) fail 'invalid installation prefix';; esac
prefix=${prefix%/}; [ -n "$prefix" ] || fail 'cannot install into the filesystem root'
parent=$prefix
while [ "$parent" != / ]; do
  [ ! -L "$parent" ] || fail "installation prefix contains a symbolic link: $parent"
  [ ! -e "$parent" ] || [ -d "$parent" ] || fail "installation prefix is not a directory: $parent"
  parent=${parent%/*}; [ -n "$parent" ] || parent=/
done
case "$(uname -s):$(uname -m)" in
  Darwin:arm64|Darwin:aarch64) target=aarch64-apple-darwin;;
  Darwin:x86_64) target=x86_64-apple-darwin;;
  Linux:aarch64|Linux:arm64) target=aarch64-unknown-linux-gnu;;
  Linux:x86_64|Linux:amd64) target=x86_64-unknown-linux-gnu;;
  *) fail 'this operating system and architecture have no Desen release';;
esac
for command in curl tar awk cmp mktemp; do command -v "$command" >/dev/null 2>&1 || fail "$command is required"; done
if command -v sha256sum >/dev/null 2>&1; then
  checksum() { sha256sum "$1" | awk '{ print $1 }'; }
elif command -v shasum >/dev/null 2>&1; then
  checksum() { shasum -a 256 "$1" | awk '{ print $1 }'; }
else fail 'sha256sum or shasum is required'; fi
temporary=$(mktemp -d "${TMPDIR:-/tmp}/desen-install.XXXXXXXX")
staging= link= lock=
cleanup() {
  rm -rf "$temporary"
  [ -z "$staging" ] || rm -rf "$staging"
  [ -z "$link" ] || rm -f "$link"
  [ -z "$lock" ] || rmdir "$lock"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
download() {
  if [ "$protocol" = https ]; then
    curl --disable --proto '=https' --proto-redir '=https' --tlsv1.2 --fail --location --silent --show-error \
      --connect-timeout 10 --max-time 120 --max-filesize "$3" "$1" --output "$2" || return 1
  else
    curl --disable --proto '=http' --fail --silent --show-error --connect-timeout 10 --max-time 120 \
      --max-filesize "$3" "$1" --output "$2" || return 1
  fi
  [ "$(wc -c < "$2" | tr -d '[:space:]')" -le "$3" ] || fail 'release download exceeds its size limit'
}
name=desen-$version-$target.tar.gz
download "$server/releases/$version/manifest.json" "$temporary/manifest.json" 262144 || fail 'cannot download release manifest'
awk -v release="$version" -v target="$target" '
  { line = $0; sub(/^[[:space:]]+/, "", line); sub(/,$/, "", line);
    if (line == "\"format\": 1") formats++;
    if (line == "\"version\": \"" release "\"") versions++;
    if (line == "\"" target "\": {") targets++;
  }
  END { if (formats != 1 || versions != 1 || targets != 1) exit 1 }' "$temporary/manifest.json" || fail 'release manifest differs or does not include this operating system and architecture'
engine=$(LC_ALL=C awk '
  { line = $0; sub(/^[[:space:]]+/, "", line); sub(/,$/, "", line);
    if (line ~ /^"engine": "[0-9]+\.[0-9]+\.[0-9]+"$/) {
      value = substr(line, 12, length(line) - 12); count++;
      split(value, numbers, ".");
      for (i = 1; i <= 3; i++) if (numbers[i] ~ /^0[0-9]/) exit 1;
    }
  }
  END { if (count != 1) exit 1; print value }' "$temporary/manifest.json") || fail 'release manifest differs: invalid engine compatibility'
artifact=$(awk -v target="$target" -v filename="$name" '
  $0 == "    \"" target "\": {" { selected = 1; next }
  selected && /^    }[,]?$/ { selected = 0; next }
  selected {
    line = $0; sub(/^[[:space:]]+/, "", line); sub(/,$/, "", line);
    if (line ~ /^"sha256": "[0-9a-f]+"$/) {
      hash = substr(line, 12, length(line) - 12); hashes++;
    } else if (line == "\"file\": \"" filename "\"") files++;
    else if (line ~ /^"bytes": [1-9][0-9]*$/) { bytes = substr(line, 10); sizes++ }
    else invalid = 1;
  }
  END {
    if (invalid || hashes != 1 || length(hash) != 64 || files != 1 || sizes != 1 || bytes + 0 > 104857600) exit 1;
    print hash " " bytes;
  }' "$temporary/manifest.json") || fail 'release manifest artifact metadata differs'
manifest_hash=${artifact%% *}
manifest_bytes=${artifact#* }
download "$server/releases/$version/SHA256SUMS" "$temporary/SHA256SUMS" 65536 || fail 'cannot download release checksums'
expected=$(awk -v name="$name" '$2 == name { if ($1 !~ /^[0-9a-f]+$/ || length($1) != 64) exit 1; count++; hash = $1 } END { if (count != 1) exit 1; print hash }' "$temporary/SHA256SUMS") || fail 'release does not include this operating system and architecture'
[ "$expected" = "$manifest_hash" ] || fail 'manifest and release checksums differ'
download "$server/releases/$version/$name" "$temporary/release.tar.gz" 104857600 || fail 'cannot download release archive'
[ "$(wc -c < "$temporary/release.tar.gz" | tr -d '[:space:]')" = "$manifest_bytes" ] || fail 'release byte count differs from manifest'
[ "$(checksum "$temporary/release.tar.gz")" = "$expected" ] || fail 'release checksum differs'
tar -tzf "$temporary/release.tar.gz" > "$temporary/paths" || fail 'invalid release archive'
LC_ALL=C awk '
  { if (seen[$0]++) exit 1; }
  /^(bin\/desen|release\.json|release\.txt|web\/(index\.html|desen_shell_web\.wasm|THIRD-PARTY-NOTICES\.txt|[A-Za-z0-9_-]+\.js))$/ { next }
  { exit 1 }' "$temporary/paths" || fail 'archive contains unsafe or unexpected paths'
tar -tvzf "$temporary/release.tar.gz" > "$temporary/types" || fail 'invalid release archive'
LC_ALL=C awk 'substr($0, 1, 1) != "-" { exit 1 }' "$temporary/types" || fail 'archive contains links or non-regular files'
for required in bin/desen release.json release.txt web/index.html web/desen.js web/engine.js web/worker.js web/worker-engine.js web/desen_shell_web.wasm; do
  awk -v name="$required" '$0 == name { found = 1 } END { if (!found) exit 1 }' "$temporary/paths" || fail "release lacks $required"
done
mkdir "$temporary/payload"
tar -xzf "$temporary/release.tar.gz" -C "$temporary/payload" || fail 'cannot extract release'
printf 'desen-release 1\nversion %s\nengine %s\ntarget %s\n' "$version" "$engine" "$target" > "$temporary/expected-release"
cmp -s "$temporary/expected-release" "$temporary/payload/release.txt" || fail 'archive release metadata differs'
[ "$("$temporary/payload/bin/desen" --version)" = "desen $product" ] || fail 'native product version differs'
[ "$("$temporary/payload/bin/desen" --engine-version)" = "desen-engine $engine" ] || fail 'native engine compatibility differs'
destination=$prefix/lib/desen/$version/$target
for directory in "$prefix/bin" "$prefix/lib" "$prefix/lib/desen" "$prefix/lib/desen/$version" "$destination"; do
  [ ! -L "$directory" ] || fail "installation directory is a symbolic link: $directory"
  [ ! -e "$directory" ] || [ -d "$directory" ] || fail "installation path is not a directory: $directory"
done
if [ -e "$prefix/bin/desen" ] || [ -L "$prefix/bin/desen" ]; then
  [ -L "$prefix/bin/desen" ] || fail 'existing bin/desen is not a Desen installation link'
  case "$(readlink "$prefix/bin/desen")" in "$prefix/lib/desen/"*/bin/desen) ;; *) fail 'existing bin/desen belongs to another installation';; esac
fi
mkdir -p "$prefix/bin" "$prefix/lib/desen/$version"
lock_candidate=$prefix/lib/desen/$version/.install-lock-$target
mkdir "$lock_candidate" || fail 'another installation is active for this release'
lock=$lock_candidate
if [ -d "$destination" ]; then
  [ ! -L "$destination/.archive-sha256" ] && [ -f "$destination/.archive-sha256" ] && [ "$(cat "$destination/.archive-sha256")" = "$expected" ] || fail 'installed release differs; choose another release version'
  for directory in "$destination/bin" "$destination/web"; do [ ! -L "$directory" ] && [ -d "$directory" ] || fail 'installed release contains a linked runtime directory'; done
  while IFS= read -r path; do
    [ ! -L "$destination/$path" ] && [ -f "$destination/$path" ] && cmp -s "$destination/$path" "$temporary/payload/$path" || fail 'installed release files differ; choose another release version'
  done < "$temporary/paths"
else
  staging=$(mktemp -d "$prefix/lib/desen/$version/.install.XXXXXXXX")
  cp -R "$temporary/payload/." "$staging/"
  printf '%s\n' "$expected" > "$staging/.archive-sha256"
  mv "$staging" "$destination"
  staging=
fi
link=$prefix/bin/.desen-install.$$
[ ! -e "$link" ] && [ ! -L "$link" ] || fail 'temporary installation link already exists'
ln -s "$destination/bin/desen" "$link"
mv -f "$link" "$prefix/bin/desen"
link=
printf 'Installed Desen %s: %s/bin/desen\n' "$version" "$prefix"
case ":${PATH:-}:" in *":$prefix/bin:"*) ;; *) printf 'Add %s/bin to PATH in your shell configuration to use desen directly.\n' "$prefix";; esac
