#!/usr/bin/env bash
# Counts raw pointer sites outside `unsafe` in lib/ with the real type checker.
# usage: unsafe_audit.sh [dir ...]   (top-level directories of lib/, default: all)
# env: FIRNC, JOBS (parallel compiles), AUDIT_SITES=<file> keeps the unique sites,
#      AUDIT_BY_DIR=1 prints one row per top-level directory instead of per file.
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
export FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
export FIRNLIB=$ROOT/lib
JOBS=${JOBS:-4}
[ -x "$FIRNC" ] || { echo "unsafe_audit: no compiler at $FIRNC" >&2; exit 2; }
WORK=$(mktemp -d)
export WORK ROOT
trap 'rm -rf "$WORK"' EXIT
if [ "$#" -eq 0 ]; then
    set -- $(cd "$ROOT/lib" && ls -d */ | tr -d /)
fi

compile_module() {
    local dir=$1 rc=0
    shift
    "$FIRNC" "$@" --emit=asm --unsafe=warn "$dir/m.fi" -o "$dir/m.s" >"$dir/log" 2>&1 || rc=1
    grep 'warning\[' "$dir/log" | cut -d' ' -f1 >>"$dir.sites"
    return $rc
}
audit_module() {
    local module=$1 dir
    dir=$(mktemp -d "$WORK/m.XXXXXX")
    bash "$ROOT/tools/safety/unsafe_wrapper.sh" "$module" >"$dir/m.fi"
    # Empty for the host target, so deliberately unquoted below.
    local target
    target=$(bash "$ROOT/tools/safety/unsafe_wrapper.sh" --flags "$module")
    if ! compile_module "$dir" $target; then
        # Some modules only build for Windows (window.win32): measure them there too.
        [ -z "$target" ] && compile_module "$dir" --target=x86_64-windows || echo "$module" >"$dir.broken"
    fi
    rm -rf "$dir"
}
export -f audit_module compile_module

for dir in "$@"; do
    (cd "$ROOT/lib" && find "$dir" -name '*.fi')
done | sed -e 's/\.fi$//' -e 's#/#.#g' | sort >"$WORK/modules"
xargs -r -P "$JOBS" -I{} bash -c 'audit_module "$1"' _ {} <"$WORK/modules"

# The sites of a module that does not compile are missing from the count.
find "$WORK" -maxdepth 1 -name '*.broken' -exec cat {} + | sort >"$WORK/broken"
sed 's/^/unsafe_audit: does not compile, not counted: /' "$WORK/broken" >&2

# Imports pull in sites of other directories; only the requested ones are reported.
pattern=$(printf '%s|' "$@")
# A symlinked module (std/vec.fi -> rt/vec.fi) is one file: count it under its target.
aliases=$(cd "$ROOT" && find lib -type l -name '*.fi' -exec sh -c \
    'for l; do printf "s#^%s:#%s:#;" "$l" "$(realpath --relative-to=. "$l")"; done' _ {} +)
find "$WORK" -maxdepth 1 -name '*.sites' -exec cat {} + |
    sed "s#^$ROOT/##" | sed "$aliases" | grep -E "^lib/(${pattern%|})/" | sort -u >"$WORK/uniq"
[ -n "${AUDIT_SITES:-}" ] && sed "s#^lib/#$ROOT/lib/#" "$WORK/uniq" >"$AUDIT_SITES"

group() {
    if [ -n "${AUDIT_BY_DIR:-}" ]; then
        cut -d/ -f1,2
    else
        sed -E 's/:[0-9]+:[0-9]+:$//'
    fi
}
printf '%-40s %6s\n' "${AUDIT_BY_DIR:+directory}" sites
group <"$WORK/uniq" | sort | uniq -c | sort -k1,1n -k2 | awk '{printf "%-40s %6d\n", $2, $1}'
printf '%-40s %6d\n' total "$(wc -l <"$WORK/uniq")"
