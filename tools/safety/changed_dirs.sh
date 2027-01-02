#!/usr/bin/env bash
# Prints the lib/ directories the audit has to compile for the changes since a commit.
# usage: changed_dirs.sh [base]   (default: the merge base with origin/main)
set -euo pipefail
cd "$(dirname "$0")/../.."
base=${1:-$(git merge-base origin/main HEAD)}
changed=$({ git diff --name-only "$base" -- lib
            git ls-files --others --exclude-standard -- lib; } | grep '\.fi$' || true)
[ -n "$changed" ] || exit 0
{
    printf '%s\n' "$changed"
    # A symlinked module only compiles under the link's path (lib/std/map.fi -> rt/map.fi).
    find lib -type l -name '*.fi' | while read -r link; do
        target=$(realpath --relative-to=. "$link")
        if grep -qxF "$target" <<<"$changed"; then echo "$link"; fi
    done
} | cut -d/ -f2 | sort -u | while read -r dir; do
    [ -d "lib/$dir" ] && echo "$dir"
done
exit 0
