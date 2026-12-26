#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/pages.sh -- the generated modules of the page files below a folder (name.page -> name_page.fi).
#   pages.sh <folder>            write them
#   pages.sh --check <folder>    fail when one is missing or stale
# A file that another page `use`s is part of that page and gets no module of its own. FIRNC and FIRNLIB as for a build.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)
flag=()
if [ "${1:-}" = "--check" ]; then
    flag=(--check)
    shift
fi
[ $# -eq 1 ] || { echo "usage: pages.sh [--check] <folder>" >&2; exit 2; }

mapfile -t pages < <(find "$1" -name '*.page' | sort)
[ ${#pages[@]} -gt 0 ] || exit 0

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export FIRNLIB="${FIRNLIB:-$root/lib}"
"${FIRNC:-$root/compiler/target/release/firnc}" --opt-level=dev -o "$work/pagec" "$root/tools/fui/pagec/main.fi"

failed=0
for page in "${pages[@]}"; do
    if grep -qsF "use \"$(basename "$page")\"" "$(dirname "$page")"/*.page; then
        continue
    fi
    "$work/pagec" "${flag[@]}" "$page" || failed=1
done
exit $failed
