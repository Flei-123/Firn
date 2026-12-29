#!/usr/bin/env bash
# tools/deskstream/run.sh -- deskstream.dll builds, its header compiles as C, every export is there and failures come back
# as text instead of a crash (Wine: no desktop duplication, no hardware encoder).
# `run.sh --out DIR` also leaves deskstream.dll, deskstream.h, host.exe, viewer.exe and codec.exe in DIR for the run on a real Windows
# (docs/DESKSTREAM.md, "Measuring").
set -euo pipefail
cd "$(dirname "$0")/../.."
FIRNC=${FIRNC:-compiler/target/release/firnc}
if ! command -v wine >/dev/null || ! command -v x86_64-w64-mingw32-gcc >/dev/null; then
    echo "SKIP wine or mingw is missing"
    exit 0
fi
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
export FIRNLIB="$(pwd)/lib" WINEDEBUG=-all
export WINEPREFIX="${WINEPREFIX:-${HOME:-$(getent passwd "$(id -u)" | cut -d: -f6)}/.wine-firn}"

"$FIRNC" --shared --target=x86_64-windows --opt-level=release-fast --header="$D/deskstream.h" -o "$D/deskstream.dll" \
    lib/deskstream/capi.windows.fi
"$FIRNC" --target=x86_64-windows --opt-level=release-fast -o "$D/codec.exe" tools/deskstream/codec.fi
x86_64-w64-mingw32-gcc -O2 -Wall -Werror -I"$D" -o "$D/host.exe" tools/deskstream/host.c -lgdi32 -luser32
x86_64-w64-mingw32-gcc -O2 -Wall -Werror -I"$D" -o "$D/viewer.exe" tools/deskstream/viewer.c -lgdi32 -luser32 -lwinmm
if [ "${1:-}" = --out ]; then
    mkdir -p "$2"
    cp "$D/deskstream.dll" "$D/deskstream.h" "$D/host.exe" "$D/viewer.exe" "$D/codec.exe" "$2/"
fi

display=()
if [ -z "${DISPLAY:-}" ] && command -v xvfb-run >/dev/null; then display=(xvfb-run -a); fi
(cd "$D" && timeout 120 "${display[@]}" wine host.exe abi 2>/dev/null) | tr -d '\r' > "$D/abi.txt" || true
cat "$D/abi.txt"
grep -qx 'abi ok' "$D/abi.txt"
grep -q 'error text: frame rate or bit rate out of range' "$D/abi.txt"
