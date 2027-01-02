#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/windows/realpc.sh [kit...] -- builds the Windows test kits and runs them on a real Windows PC
# through `heavy --anywhere`. No argument = every kit. The PC needs nothing installed: the portable
# Python from python.org travels with the job folder and is removed with it.
# Needs compiler/target/release/firnc; the result of each kit is printed at the end.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
HEAVY=${HEAVY:-/root/jarvis/bin/heavy}
PYTHON_ZIP=python-3.12.10-embed-amd64.zip
PYTHON_URL=https://www.python.org/ftp/python/3.12.10/$PYTHON_ZIP
PYTHON_SHA256=4acbed6dd1c744b0376e3b1cf57ce906f9dc9e95e68824584c8099a63025a3c3
CACHE=${XDG_CACHE_HOME:-$HOME/.cache}/firn-realpc
declare -A BUILD=(
    [threads]="tools/windows/threadkit.sh"
    [async]="tools/async/winkit.sh windows"
    [db]="tools/db/winkit.sh windows"
    [appkit]="tools/appkit/winkit.sh windows"
    [desktop]="tools/desktop/winkit.sh"
    [dll]="tools/stack_e/winkit.sh"
)
KITS=("$@")
[ ${#KITS[@]} -gt 0 ] || KITS=(threads async db appkit desktop dll)

W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/send/kits"
for kit in "${KITS[@]}"; do
    [ -n "${BUILD[$kit]:-}" ] || { echo "unknown kit: $kit (known: ${!BUILD[*]})" >&2; exit 2; }
    echo "building $kit"
    # shellcheck disable=SC2086 # the entry is a script plus its arguments
    bash ${BUILD[$kit]} "$W/$kit.zip" > "$W/$kit.log" 2>&1 || { tail -20 "$W/$kit.log"; exit 1; }
    python3 -m zipfile -e "$W/$kit.zip" "$W/send/kits/$kit"
done
mkdir -p "$CACHE"
[ -f "$CACHE/$PYTHON_ZIP" ] || curl -sSf --max-time 300 -o "$CACHE/$PYTHON_ZIP" "$PYTHON_URL"
echo "$PYTHON_SHA256  $CACHE/$PYTHON_ZIP" | sha256sum -c --quiet
python3 -m zipfile -e "$CACHE/$PYTHON_ZIP" "$W/send/python"
# The ._pth file would keep a script's own folder off sys.path; the kits import their sibling modules.
rm "$W/send/python/"python*._pth
sed 's/$/\r/' tools/windows/realpc_run.cmd > "$W/send/run.cmd"

cd "$W/send"
"$HEAVY" --anywhere --send kits --send python --send run.cmd --fetch out --windows "run.cmd ${KITS[*]}" || true
status=0
cat out/env.txt 2>/dev/null || { echo "no result came back" >&2; exit 1; }
for kit in "${KITS[@]}"; do
    echo "== $kit"
    cat "out/$kit.txt" 2>/dev/null || echo "FAIL no output"
    # cmd.exe ends the line with CRLF.
    [ "$(tr -d '\r ' 2>/dev/null < "out/$kit.exit")" = 0 ] || { echo "== $kit FAILED"; status=1; }
done
exit $status
