#!/usr/bin/env bash
# tools/gpu/list_gate.sh [firnc] -- retained draw lists: GL calls and uploaded bytes per frame for a standing and a
# turning camera, GL picture against the CPU rasterizer, plus the negative control (recompiling every frame must fail).
set -u
cd "$(dirname "$0")/../.."
FIRNC=${1:-${FIRNC:-compiler/target/release/firnc}}
export FIRNLIB="$(pwd)/lib"
[ -e /usr/lib/x86_64-linux-gnu/libEGL.so.1 ] || { echo "   SKIP: no libEGL.so.1"; exit 0; }
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
"$FIRNC" -o "$D/gate" tools/gpu/list_gate.fi 2>"$D/err" || { echo "   FAIL: list_gate.fi does not compile"; head -5 "$D/err"; echo "RESULT mc-drawlist: FAIL"; exit 1; }
for mode in 2 3; do
    env -u DISPLAY -u EGL_PLATFORM LIST_GATE_MODE=$mode timeout 600 "$D/gate" || { echo "RESULT mc-drawlist: FAIL"; exit 1; }
done
env -u DISPLAY -u EGL_PLATFORM LIST_GATE_BREAK=1 timeout 600 "$D/gate" >"$D/neg" 2>&1
if ! grep -q '^FAIL bytes uploaded although nothing in view changed\|^FAIL lists compiled again' "$D/neg"; then
    echo "   FAIL: negative control did not fail as expected"; tail -3 "$D/neg"; echo "RESULT mc-drawlist: FAIL"; exit 1
fi
echo "   negative control: $(grep '^FAIL' "$D/neg")"
echo "RESULT mc-drawlist: ok"
