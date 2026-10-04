#!/bin/sh
# The backend-only trial guard (docs/playground-v2.md), run at merge time next to
# scripts/check.sh. It judges a candidate branch: it compares the branch's
# tip (HEAD below) with its merge base with the target, and fails when the
# playground changed. Run it from the target's checkout, never from the
# candidate's: the copy of this script that runs is the judge, and a
# candidate could weaken its own copy.
# This guard pins the editor for backend-only trials. Stages that develop
# Playground itself use scripts/check.sh; this comparison is not their gate.
#
#   scripts/trial-guard.sh BRANCH           judge BRANCH against main
#   scripts/trial-guard.sh BRANCH TARGET    ... against TARGET
#
# 1. Nothing changed in playground.desen/, scripts/playground.sh,
#    docs/samples/ or the playground test files. A playground test file the
#    merge base does not have yet is being introduced, not changed. The web
#    shell's storage test passes, and a diff in crates/desen-shell-web/web/ is shown for review.
# 2. No package under trials/ declares the id desen/playground. Every test
#    that runs at the merge base and has "playground" in its test source's
#    path or its name still runs at HEAD: shared files such as
#    crates/desen-core/src/runtime/persist/tests.rs hold playground tests
#    too. Test names come from each test binary's `--list`, minus what
#    `--list --ignored` shows.
# 3. The playground scenario gives the same outputs: every load reply and
#    tick output (frames and their pixels, requests with the storage-write
#    bytes, input results, schedules, diagnostics, semantics), digested
#    line by line by crates/desen-shell-web/tests/playground_digest.rs.
# 4. The data.schema entries are the same, apart from added function or
#    readout entries, and the playground builds the same Properties rows
#    (path, class, type, order): the panel is built from them.
# 5. The playground's selection-frame timing gate: in a release build of
#    HEAD, playground_switch_times in crates/desen-shell-web/tests/
#    playground.rs switches the selection 20 times, and the median frame
#    is within SWITCH_BUDGET_MS, one 60 Hz frame. The test prints
#    "selection switch: median <ms> ms ..."; its file is protected, so that
#    line stays as it is.
#
# A candidate's changes to this script and to scripts/check.sh are shown for
# review; they take effect once merged into the target.
#
# HEAD and the merge base are each checked out as a temporary worktree
# under .work/ and built there, so what runs is the commits, never the
# working folder's untracked files or its build. For 3 and 4 HEAD's copy of
# the digest test and its scenario module is built in both trees, so both
# sides run the same script. The temporary worktrees and their builds are
# removed on exit, also on failure or Ctrl-C. Commit first: the guard
# compares commits and refuses a tree with uncommitted changes to tracked
# files. It needs git, cargo, python3 (for cargo's JSON messages), node
# and a POSIX shell; it uses no network. With TRIAL_GUARD_KEEP=<dir>, both
# sides' digest.txt, schema.txt and playground-tests.txt are copied to
# <dir>/base and <dir>/head.
set -eu
export LC_ALL=C
export CARGO_INCREMENTAL=0
cd "$(dirname "$0")/.."
root=$(pwd)

PROTECTED_DIRS="playground.desen scripts/playground.sh docs/samples"
PROTECTED_TESTS="crates/desen-shell-web/tests/playground.rs
crates/desen-core/src/runtime/tests/playground.rs
crates/desen-core/src/eval/tests/playground.rs
crates/desen-core/src/layout/tests/playground.rs
crates/desen-shell-web/tests/support/scene.rs
crates/desen-shell-macos/tests/playground.rs
crates/desen-shell-web/tests/playground_digest.rs
crates/desen-shell-web/tests/playground_scenario/mod.rs
crates/desen-shell-web/tests/data/playground-every-kind.json
crates/desen-shell-web/web/tests/storage.test.mjs"
# What the guard builds in both trees: HEAD's copy is used in each.
DRIVER="crates/desen-shell-web/tests/playground_digest.rs
crates/desen-shell-web/tests/playground_scenario/mod.rs"
# The protected tests the guard runs at HEAD.
GUARD_TESTS="crates/desen-shell-web/web/tests/storage.test.mjs"
# 5: an absolute budget, generous next to today's median of about 2.5 ms,
# so a loaded machine still passes.
SWITCH_BUDGET_MS=16

if [ $# -lt 1 ] || [ $# -gt 2 ]; then
  echo "usage: scripts/trial-guard.sh BRANCH [TARGET]   (run it from TARGET's checkout)" >&2
  exit 2
fi
candidate="$1"
against="${2:-main}"
if ! head=$(git rev-parse --verify --quiet "$candidate^{commit}"); then
  echo "trial-guard: $candidate is not a commit" >&2
  exit 2
fi
if ! base=$(git merge-base "$head" "$against"); then
  echo "trial-guard: no merge base between $candidate and $against" >&2
  exit 2
fi
if [ "$(git rev-parse HEAD)" = "$head" ]; then
  echo "trial-guard: note: this checkout is the candidate; run the guard from $against's checkout for a verdict the candidate cannot change"
fi
for f in scripts/trial-guard.sh scripts/check.sh; do
  if ! git diff --quiet "$base" "$head" -- "$f"; then
    echo "trial-guard: note: $candidate changes $f; review it before merging"
    git --no-pager diff "$base" "$head" -- "$f"
  fi
done

# The guard runs these files from HEAD. A branch made before Playground version 2 stage S0
# has none of them yet; one that deletes them fails the guard.
for path in $DRIVER $GUARD_TESTS; do
  if git cat-file -e "$head:$path" 2>/dev/null; then
    continue
  fi
  if git cat-file -e "$base:$path" 2>/dev/null; then
    echo "FAIL: HEAD deletes $path, which the guard runs"
    echo "trial-guard: 1 check(s) failed"
    exit 1
  fi
  echo "trial-guard: HEAD has no $path, which the guard runs: the branch predates the trial guard (docs/playground-v2.md, stage S0); merge main first" >&2
  exit 2
done

failures=0
fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}

made_work=false
if [ ! -d .work ]; then
  mkdir .work
  made_work=true
fi
work=$(mktemp -d "$root/.work/trial-guard.XXXXXX")
cleanup() {
  if [ -n "${TRIAL_GUARD_KEEP:-}" ]; then
    for side in base head; do
      if [ -d "$work/out-$side" ]; then
        mkdir -p "$TRIAL_GUARD_KEEP/$side"
        cp "$work/out-$side"/*.txt "$TRIAL_GUARD_KEEP/$side/" 2>/dev/null || true
      fi
    done
  fi
  for side in base head; do
    if [ -d "$work/$side" ]; then
      git -C "$root" worktree remove --force "$work/$side" >/dev/null 2>&1 || true
    fi
  done
  rm -rf "$work"
  git -C "$root" worktree prune >/dev/null 2>&1 || true
  if [ "$made_work" = true ]; then
    rmdir "$root/.work" 2>/dev/null || true
  fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

echo "trial-guard: $candidate ($(git rev-parse --short "$head")) against the merge base $(git rev-parse --short "$base") with $against"
git worktree add --quiet --detach "$work/head" "$head"
# shellcheck disable=SC2086 # the lists are space-separated paths without spaces
untracked=$(git ls-files --others --exclude-standard -- $PROTECTED_DIRS $PROTECTED_TESTS)
if [ -n "$untracked" ]; then
  echo "note: untracked files in the working folder are in no commit and were not checked:"
  echo "$untracked" | sed 's/^/  /'
fi

# 1. Protected files.
# shellcheck disable=SC2086 # the lists are space-separated paths without spaces
changed=$(git diff --name-status "$base" "$head" -- $PROTECTED_DIRS)
if [ -n "$changed" ]; then
  fail "the playground's files changed:"
  echo "$changed" | sed 's/^/  /'
fi
for path in $PROTECTED_TESTS; do
  if git diff --quiet "$base" "$head" -- "$path"; then
    continue
  fi
  if git cat-file -e "$base:$path" 2>/dev/null; then
    fail "the playground test file $path changed"
  else
    echo "note: $path is introduced by this branch"
  fi
done

# The web shell's page code may change only by general, backward-compatible
# additions (docs/playground-v2.md), which takes a reader: a diff is shown, not
# failed. The storage key and encoding used by state.persistence values
# are pinned by crates/desen-shell-web/web/tests/storage.test.mjs, run here.
web_changed=$(git diff --name-status "$base" "$head" -- crates/desen-shell-web/web)
if [ -n "$web_changed" ]; then
  echo "review: crates/desen-shell-web/web/ differs from the merge base; only general, backward-compatible additions belong there:"
  echo "$web_changed" | sed 's/^/  /'
  git diff "$base" "$head" -- crates/desen-shell-web/web ':(exclude)crates/desen-shell-web/web/tests' | sed 's/^/  | /'
fi
if ! node "$work/head/crates/desen-shell-web/web/tests/storage.test.mjs" >"$work/storage.log" 2>&1; then
  sed 's/^/  /' "$work/storage.log" | head -n 20
  fail "crates/desen-shell-web/web/tests/storage.test.mjs failed: the web shell no longer stores or reads values as the state.persistence protocol needs"
fi

# 2. No trial package takes the playground's id. The id may be followed by
# a comment; desen/playground-trial and the like are other ids.
for manifest in $(git ls-tree -r --name-only "$head" -- trials | grep '/package\.dsn$' || true); do
  if git show "$head:$manifest" | grep -Eq '^package[[:space:]]+desen/playground([[:space:]]|/|$)'; then
    fail "$manifest declares the id desen/playground"
  fi
done

# Names what differs in the first differing lines of two digests, and
# counts them. A line is "<session> <n> <step>: frame H pixels H ..."; a
# load reply's line is "<session> load: H".
summarize_digests() {
  awk '
    function label(line) { return substr(line, 1, index(line, ": ") - 1) }
    function parts(line, into,    n, i, fields) {
      n = split(substr(line, index(line, ": ") + 2), fields, " ")
      for (i = 1; i < n; i += 2) into[fields[i]] = fields[i + 1]
    }
    NR == FNR { base[FNR] = $0; lines = FNR; next }
    {
      seen = FNR
      if (FNR > lines) { extra++; next }
      if (base[FNR] == $0) next
      differ++
      if (differ > 5) next
      if (label(base[FNR]) != label($0)) {
        print "  line " FNR ": the steps differ: merge base \"" label(base[FNR]) "\", HEAD \"" label($0) "\""
        next
      }
      split("", b)
      split("", h)
      parts(base[FNR], b)
      parts($0, h)
      which = ""
      n = split("frame pixels semantics requests inputs schedule diagnostics", keys, " ")
      for (i = 1; i <= n; i++) if (b[keys[i]] != h[keys[i]]) which = which " " keys[i]
      if (which == "") which = " the whole output"
      print "  line " FNR " (" label($0) "):" which
    }
    END {
      if (seen < lines) print "  HEAD has " lines - seen " fewer lines"
      if (extra) print "  HEAD has " extra " more lines"
      print "  " differ + 0 " of " lines " lines differ"
    }
  ' "$1" "$2"
}

# The test binaries in cargo's JSON messages on stdin, as "<test source>
# <tab> <binary>", the source relative to the current folder.
TEST_BINARIES='
import json, os, sys
root = os.path.realpath(os.getcwd())
for line in sys.stdin:
    message = json.loads(line)
    if message.get("reason") == "compiler-artifact" and message["profile"]["test"] and message["executable"]:
        source = os.path.relpath(os.path.realpath(message["target"]["src_path"]), root)
        print(source, message["executable"], sep="\t")
'
tab=$(printf '\t')

# 2, the tests. Builds every test of the tree $1 into the target folder $2
# and writes to $3 the active ones whose "<test source>::<test name>" has
# "playground", sorted; the build's messages go to $3.log.
list_playground_tests() {
  (
    cd "$1" &&
      CARGO_TARGET_DIR="$2" cargo test --workspace --no-run --message-format=json-render-diagnostics >"$3.json" 2>"$3.log" &&
      python3 -c "$TEST_BINARIES" <"$3.json" >"$3.binaries"
  ) || return 1
  : >"$3.all"
  while IFS="$tab" read -r source binary; do
    "$binary" --list --ignored </dev/null >"$3.ignored" 2>>"$3.log" || return 1
    sed -n 's/: test$//p' "$3.ignored" | sort >"$3.ignored.names"
    "$binary" --list </dev/null >"$3.listed" 2>>"$3.log" || return 1
    sed -n 's/: test$//p' "$3.listed" | sort | comm -23 - "$3.ignored.names" | sed "s|^|$source::|" >>"$3.all"
  done <"$3.binaries"
  grep playground "$3.all" | sort >"$3" || true
}

# 3 and 4. The scenario's outputs and the schema rows, in both trees.
# Runs the driver's ignored tests in the tree $1, writing into $2, building
# into the target folder $3.
run_driver() {
  mkdir -p "$2"
  (
    cd "$1" &&
      CARGO_TARGET_DIR="$3" DESEN_GUARD_OUT="$2" \
        cargo test --quiet -p desen-shell-web --test playground_digest -- --ignored --test-threads 2
  ) >"$2/log" 2>&1
}

if [ "$base" = "$head" ]; then
  echo "note: HEAD is the merge base; there are no outputs to compare"
else
  git worktree add --quiet --detach "$work/base" "$base"
  mkdir -p "$work/out-base" "$work/out-head"
  listed=true
  for side in base head; do
    name="the merge base"
    [ "$side" = base ] || name=HEAD
    echo "trial-guard: building and listing the tests at $name"
    if ! list_playground_tests "$work/$side" "$work/target-$side" "$work/out-$side/playground-tests.txt"; then
      tail -n 30 "$work/out-$side/playground-tests.txt.log"
      fail "the tests did not build or list at $name"
      listed=false
    fi
  done
  if [ "$listed" = true ]; then
    gone=$(comm -23 "$work/out-base/playground-tests.txt" "$work/out-head/playground-tests.txt")
    if [ -n "$gone" ]; then
      fail "playground tests that run at the merge base do not run at HEAD (ignored, renamed or removed):"
      echo "$gone" | sed 's/^/  /'
    else
      echo "note: HEAD runs all $(wc -l <"$work/out-base/playground-tests.txt" | tr -d ' ') playground tests the merge base runs"
    fi
  fi
  # The driver joins the merge base's tree after its tests are listed.
  for path in $DRIVER; do
    mkdir -p "$(dirname "$work/base/$path")"
    git show "$head:$path" >"$work/base/$path"
  done
  ran=true
  echo "trial-guard: running the playground scenario at the merge base"
  if ! run_driver "$work/base" "$work/out-base" "$work/target-base"; then
    tail -n 30 "$work/out-base/log"
    fail "the playground scenario did not run at the merge base (HEAD's driver may use an API the base lacks)"
    ran=false
  fi
  echo "trial-guard: running the playground scenario at HEAD"
  if ! run_driver "$work/head" "$work/out-head" "$work/target-head"; then
    tail -n 30 "$work/out-head/log"
    fail "the playground scenario did not run at HEAD"
    ran=false
  fi
  for side in base head; do
    for file in digest.txt schema.txt; do
      if [ "$ran" = true ] && [ ! -s "$work/out-$side/$file" ]; then
        fail "the playground scenario wrote no $file at the $side"
        ran=false
      fi
    done
  done
fi

if [ "${ran:-false}" = true ]; then
  if ! cmp -s "$work/out-base/digest.txt" "$work/out-head/digest.txt"; then
    fail "the playground scenario's outputs differ from the merge base's:"
    summarize_digests "$work/out-base/digest.txt" "$work/out-head/digest.txt"
  fi
  grep '^row ' "$work/out-base/schema.txt" >"$work/rows.base" || true
  grep '^row ' "$work/out-head/schema.txt" >"$work/rows.head" || true
  if ! cmp -s "$work/rows.base" "$work/rows.head"; then
    fail "the Properties rows changed (merge base <, HEAD >):"
    diff "$work/rows.base" "$work/rows.head" | head -n 40 | sed 's/^/  /' || true
  fi
  grep '^entry ' "$work/out-base/schema.txt" | sort >"$work/entries.base" || true
  grep '^entry ' "$work/out-head/schema.txt" | sort >"$work/entries.head" || true
  removed=$(comm -23 "$work/entries.base" "$work/entries.head")
  added=$(comm -13 "$work/entries.base" "$work/entries.head")
  refused=$(echo "$added" | awk 'NF && $3 != "function" && $3 != "readout"')
  allowed=$(echo "$added" | awk 'NF && ($3 == "function" || $3 == "readout")')
  if [ -n "$removed" ]; then
    fail "data.schema entries were removed or changed class:"
    echo "$removed" | sed 's/^/  /'
  fi
  if [ -n "$refused" ]; then
    fail "data.schema entries were added that are neither functions nor readouts:"
    echo "$refused" | sed 's/^/  /'
  fi
  if [ -n "$allowed" ]; then
    echo "note: added function or readout entries:"
    echo "$allowed" | sed 's/^/  /'
  fi
fi

# 5. The selection switch, timed at HEAD.
if [ "$base" != "$head" ]; then
  echo "trial-guard: timing the playground's selection switch at HEAD (release build)"
  if ! (
    cd "$work/head" &&
      CARGO_TARGET_DIR="$work/target-head" cargo test --release --quiet -p desen-shell-web --test playground \
        playground_switch_times -- --ignored --exact --nocapture --test-threads 1
  ) >"$work/switch.log" 2>&1; then
    tail -n 30 "$work/switch.log"
    fail "the selection-switch timing test did not run"
  else
    median=$(sed -n 's/^selection switch: median *\([0-9][0-9.]*\) ms .*/\1/p' "$work/switch.log")
    if [ -z "$median" ]; then
      sed 's/^/  /' "$work/switch.log" | tail -n 10
      fail "the selection-switch timing test printed no median"
    elif awk -v median="$median" -v budget="$SWITCH_BUDGET_MS" 'BEGIN { exit !(median + 0 <= budget + 0) }'; then
      echo "note: the selection switch takes $median ms at the median (budget $SWITCH_BUDGET_MS ms)"
    else
      fail "the selection switch takes $median ms at the median, over its $SWITCH_BUDGET_MS ms budget"
    fi
  fi
fi

if [ "$failures" -gt 0 ]; then
  echo "trial-guard: $failures check(s) failed"
  exit 1
fi
echo "trial-guard: ok"
