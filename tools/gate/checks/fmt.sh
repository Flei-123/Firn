#!/usr/bin/env bash
# The tree (or the files given as arguments) is in the canonical shape of firnfmt. The full proof (token stream,
# syntax tree, idempotence) stays in tools/fmt/run.sh.
set -uo pipefail
cd "$(dirname "$0")/../../.."
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
"$FIRNC" --opt-level=release-fast tools/fmt/firnfmt.fi -o "$T/firnfmt" || exit 1
[ "$#" -gt 0 ] || set -- $(bash tools/fmt/sources.sh)
"$T/firnfmt" -c "$@" 2>/dev/null |
    sed -n 's/^\(.*\) is not formatted$/RED fmt:\1/p' > "$T/red"
cat "$T/red"
[ ! -s "$T/red" ]
