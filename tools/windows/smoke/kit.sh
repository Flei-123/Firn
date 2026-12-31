#!/usr/bin/env bash
# Packs smoke.ps1 and its programs into one zip for a Windows machine.
#   tools/windows/smoke/kit.sh OUT.zip
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../../.." && pwd)
OUT=$(realpath -m "${1:?usage: kit.sh OUT.zip}")

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT

cp "$HERE/smoke.ps1" "$HERE/programs.txt" "$STAGE/"
while read -r program; do
    head -1 "$ROOT/$program" | grep >/dev/null -c '^// expect_exit: ' \
        || { echo "kit: $program lacks an expect_exit header" >&2; exit 1; }
    install -D -m 644 "$ROOT/$program" "$STAGE/$program"
done < <(grep -v '^#' "$HERE/programs.txt")

rm -f "$OUT"
(cd "$STAGE" && zip -qr "$OUT" .)
echo "kit: $OUT"
