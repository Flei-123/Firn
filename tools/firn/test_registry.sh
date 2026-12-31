#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# The package index from end to end with the three packages of examples/pkg_registry:
# publish, search, add, versions, yank, checksums, and hostile input.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
FI=$ROOT/tools/firn/firn
W=$(mktemp -d "${TMPDIR:-/tmp}/firn-registry-test.XXXXXX")
trap 'rm -rf "$W"' EXIT
export FIRN_CACHE=$W/cache FIRN_PKG_CACHE=$W/pkgcache FIRN_REGISTRY=$W/index
export GIT_AUTHOR_NAME=firn GIT_AUTHOR_EMAIL=firn@localhost GIT_COMMITTER_NAME=firn GIT_COMMITTER_EMAIL=firn@localhost
# The throwaway repositories must not run the machine's global hooks (they may reject this identity).
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.hooksPath GIT_CONFIG_VALUE_0=/dev/null
unset FIRN_OFFLINE FIRN_PUBLISH_URL
FAILS=0
check() { local name=$1; shift; if "$@" > "$W/out" 2> "$W/err"; then printf '  %-60s ok\n' "$name"; else printf '  %-60s FAIL %s\n' "$name" "$(cat "$W/out" "$W/err" | tail -3 | tr '\n' ' ')"; FAILS=$((FAILS + 1)); fi; }
# $1 = expected text of the refusal, rest = the command that must fail.
refused() { local want=$1; shift; ! "$@" > "$W/refused" 2>&1 && grep -qF -- "$want" "$W/refused" || { cat "$W/refused"; return 1; }; }
export -f refused; export W

# A working copy of one example package with its own bare repository as origin.
seed() {
    git init -q --bare -b main "$W/$1.git"
    cp -r "$ROOT/examples/pkg_registry/$1" "$W/$1"
    printf '/.firn/\n/firn.lock\n' > "$W/$1/.gitignore"
    ( cd "$W/$1" && git init -q -b main . && git remote add origin "file://$W/$1.git" )
}
commit() { ( cd "$W/$1" && git add -A && git commit -q --allow-empty -m "$2" ); }
push() { ( cd "$W/$1" && git push -q origin HEAD:main ); }
release() {
    sed -i "s/^version .*/version  $2/" "$W/$1/firn.package"
    commit "$1" "release $2" && push "$1" && "$FI" publish "$W/$1"
}

mkdir -p "$W/index"
git init -q -b main "$W/index"
seed mathkit; seed textkit; seed report

commit mathkit "first"
check "publish refuses a commit that is not pushed" refused "push it first" "$FI" publish "$W/mathkit"
for v in 1.0.0 1.2.0 1.3.0 2.0.0; do check "publish mathkit $v" release mathkit "$v"; done
check "republish of a version is refused" refused "is already published" "$FI" publish "$W/mathkit"
check "one index file with four releases" bash -c "[ \$(wc -l < '$W/index/packages/mathkit') -eq 4 ]"
echo "// local" >> "$W/mathkit/src/mathkit.fi"
check "publish refuses a dirty tree" refused "commit first" "$FI" publish "$W/mathkit"
git -C "$W/mathkit" checkout -q .

sed -i '/^edition/d' "$W/mathkit/firn.package"
commit mathkit "drop edition" && push mathkit
check "publish refuses a package without an edition" refused "no 'edition' line" "$FI" publish "$W/mathkit"
sed -i 's/^version .*/&\nedition  2026/' "$W/mathkit/firn.package"
commit mathkit "edition" && push mathkit

( cd "$W/textkit" && "$FI" add 'mathkit@^1' > /dev/null )
check "publish a package with a registry dependency" release textkit 1.0.0
( cd "$W/report" && "$FI" add textkit > /dev/null )
check "publish a package two levels up" release report 1.0.0
check "search lists every package" bash -c "'$FI' search | grep -c . | grep >/dev/null -cx 3"
check "search filters and shows the newest version" bash -c "'$FI' search math | grep >/dev/null -c '^mathkit .*2.0.0 (4 versions)'"

"$FI" new console "$W/app" > /dev/null 2>&1 || (cd "$W" && "$FI" new app --console > /dev/null)
cd "$W/app" || exit 1
printf 'import report\n\nfn main() -> i32 {\n    report.header(3)\n    return 0\n}\n' > src/main.fi
check "add report brings textkit and mathkit" bash -c "'$FI' add report; [ -f .firn/deps/report/.firn/deps/textkit/.firn/deps/mathkit/firn.package ] && grep -q '^needs    report' firn.package || { '$FI' tree; false; }"
check "program builds from the index packages and runs" bash -c "'$FI' build . -o ./prog && [ \"\$(./prog)\" = 'report width 26' ]"
check "lock file lists all three" bash -c "[ \$(grep -cE '^package (mathkit|report|textkit) ' firn.lock) -eq 3 ]"
check "verify passes" "$FI" verify
check "locked rebuild passes" "$FI" build . -o ./prog2 --locked
"$FI" remove report > /dev/null

check "add mathkit@^1.2 picks 1.3.0" bash -c "'$FI' add 'mathkit@^1.2' | grep >/dev/null -c 'mathkit 1.3.0'"
check "firn.deps keeps the requirement" bash -c "awk '\$1 == \"mathkit\" && \$3 == \"@^1.2\"' firn.deps | grep >/dev/null -c ."
check "add twice is refused" refused "already a dependency" "$FI" add 'mathkit@^1.2'
check "update stays inside the requirement" bash -c "'$FI' deps update mathkit | grep >/dev/null -c 'unchanged mathkit'"
"$FI" remove mathkit > /dev/null
check "add without requirement picks 2.0.0" bash -c "'$FI' add mathkit | grep >/dev/null -c 'mathkit 2.0.0'"
"$FI" remove mathkit > /dev/null
check "~1.0 picks 1.0.0" bash -c "'$FI' add 'mathkit@~1.0' | grep >/dev/null -c 'mathkit 1.0.0'"
"$FI" remove mathkit > /dev/null
check "a range with blanks is stored with commas" bash -c "'$FI' add 'mathkit@>=1.0, <1.3' | grep >/dev/null -c 'mathkit 1.2.0' && grep -q ' @>=1.0,<1.3 ' firn.deps && '$FI' deps update mathkit"
"$FI" remove mathkit > /dev/null
check "unsatisfiable requirement lists the versions" refused "available: 1.0.0 1.2.0 1.3.0 2.0.0" "$FI" add 'mathkit@^3'
check "bad requirement is reported" refused "bad version requirement" "$FI" add 'mathkit@^^'
check "unknown package is reported" refused "not in the registry" "$FI" add nothere
check "a bundled module needs no add" bash -c "'$FI' add std.json | grep >/dev/null -c 'ships with Firn'"
check "yank hides a version" bash -c "'$FI' yank mathkit 2.0.0 | grep >/dev/null -c yanked"
check "a yanked version is skipped" bash -c "'$FI' add mathkit | grep >/dev/null -c 'mathkit 1.3.0'"
"$FI" remove mathkit > /dev/null

cp "$W/index/packages/mathkit" "$W/mathkit.good"
sed -i 's/^\(1\.3\.0 [^ ]* [^ ]*\) [0-9a-f]\{64\}/\1 0000000000000000000000000000000000000000000000000000000000000000/' "$W/index/packages/mathkit"
check "a tampered checksum is refused" refused "checksum mismatch for mathkit 1.3.0" "$FI" add 'mathkit@1.3'
check "the refused package is not left behind" bash -c "[ ! -d .firn/deps/mathkit ] && ! grep -q mathkit firn.deps 2>/dev/null"
printf '9.0.0 ext::sh\\x20-c\\x20id %s %s\n' "$(printf '1%.0s' $(seq 40))" "$(printf '1%.0s' $(seq 64))" > "$W/index/packages/mathkit"
check "an index URL that runs a program is refused" refused "bad line in the registry entry" "$FI" add mathkit
cp "$W/mathkit.good" "$W/index/packages/mathkit"

check "a name that leaves the directory is refused" refused "bad package name" "$FI" add '../escape'
printf 'keep\n' > "$W/victim"
seed_hostile() {
    mkdir -p "$W/$1/src" && git init -q -b main "$W/$1"
    printf 'package  %s\nversion  1.0.0\nedition  2026\nsource   src\n' "$1" > "$W/$1/firn.package"
    printf 'fn nothing() {\n}\n' > "$W/$1/src/$1.fi"
}
seed_hostile evildeps
printf '../../../../victim file://%s/mathkit.git - - -\n' "$W" > "$W/evildeps/firn.deps"
commit evildeps first
check "a dependency with a path as name is refused" refused "bad package name" "$FI" add evildeps "file://$W/evildeps"
check "nothing outside was touched" grep -qx keep "$W/victim"
"$FI" remove evildeps > /dev/null 2>&1
seed_hostile evilneeds
printf 'needs    mathkit %s/mathkit\n' "$W" >> "$W/evilneeds/firn.package"
commit evilneeds first
check "a package that needs a directory outside is refused" refused "outside of the package" "$FI" add evilneeds "file://$W/evilneeds"
seed_hostile evillink
ln -s "$W/victim" "$W/evillink/src/stolen.fi"
commit evillink first
check "a symlink of a package is never followed" bash -c "'$FI' add evillink 'file://$W/evillink' && [ ! -L .firn/deps/evillink/src/stolen.fi ]"
"$FI" remove evillink > /dev/null 2>&1

git -C "$W/index" add -A && git -C "$W/index" commit -q -m entries
git clone -q --bare "$W/index" "$W/index.git"
export FIRN_REGISTRY=file://$W/index.git
check "search reads an index that is a git repository" bash -c "'$FI' search report | grep >/dev/null -c '^report '"
check "add from a git index" bash -c "'$FI' add 'mathkit@^1' | grep >/dev/null -c 'mathkit 1.3.0'"
check "publish needs a local index checkout" refused "local index checkout" "$FI" publish "$W/mathkit"
check "offline fetch works from the cache" env FIRN_OFFLINE=1 "$FI" fetch

echo "firn registry: $FAILS failure(s)"
[ "$FAILS" -eq 0 ]
