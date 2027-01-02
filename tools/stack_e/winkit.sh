#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/stack_e/winkit.sh [out.zip] -- the Windows DLL tiers of run_g5.sh as a ZIP for a real Windows PC.
# The DLLs come from firnc, the C hosts from MinGW; the other side needs only Python 3 (`py run.py`).
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$ROOT/lib"
OUT=$(realpath -m "${1:-$ROOT/build/windows-dll-kit.zip}")
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
K=$W/dll-kit
mkdir -p "$K" "$(dirname "$OUT")"

# host source | DLL source | DLL | host arguments after the DLL | text a passing run prints
CASES='host_win.c|lib_win.fi|exports.dll|win|all ok
host_win.c|lib_rt.fi|runtime.dll|rt|all ok
host_abi.c|lib_abi.fi|abi.dll||host_abi: all ok
host_struct.c|lib_struct.fi|struct.dll||host_struct: all ok
host_attach_win.c|lib_rt.fi|attach.dll||ok  host_attach
host_noattach_win.c|lib_rt.fi|noattach.dll||ok  host_noattach
host_remap_win.c|lib_rt.fi|remap.dll||ok  host_remap
host_v128stack.c|lib_v128stack.fi|v128.dll||ok  host_v128stack'

while IFS='|' read -r host lib dll args marker; do
    exe=${dll%.dll}.exe
    x86_64-w64-mingw32-gcc -O1 -static -o "$K/$exe" "tools/stack_e/$host"
    "$FIRNC" --shared --target=x86_64-windows -o "$K/$dll" "tools/stack_e/$lib"
    printf '%s|%s|%s|%s\n' "$exe" "$dll" "$args" "$marker" >> "$K/cases.txt"
done <<< "$CASES"
cp tools/stack_e/winkit_run.py "$K/run.py"
(cd "$W" && python3 -m zipfile -c "$OUT" dll-kit)
echo "$OUT"
