#!/usr/bin/env bash
# tools/gpu/occ_gate.sh [firnc] -- two pass occlusion culling of the GL back end: same picture with and without it, and
# it leaves something out; plus the negative control (culling never switched on must fail "nothing culled").
set -u
cd "$(dirname "$0")/../.."
FIRNC=${1:-${FIRNC:-compiler/target/release/firnc}}
export FIRNLIB="$(pwd)/lib"
[ -e /usr/lib/x86_64-linux-gnu/libEGL.so.1 ] || { echo "   SKIP: no libEGL.so.1"; exit 0; }
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
"$FIRNC" -o "$D/gate" tools/gpu/occ_gate.fi 2>"$D/err" || { echo "   FAIL: occ_gate.fi does not compile"; head -5 "$D/err"; echo "RESULT mc-occlusion: FAIL"; exit 1; }
env -u DISPLAY -u EGL_PLATFORM timeout 600 "$D/gate" || { echo "RESULT mc-occlusion: FAIL"; exit 1; }
env -u DISPLAY -u EGL_PLATFORM OCC_GATE_BREAK=1 timeout 600 "$D/gate" >"$D/neg" 2>&1
if ! grep -q '^FAIL nothing culled' "$D/neg"; then
    echo "   FAIL: negative control did not fail as expected"; tail -3 "$D/neg"; echo "RESULT mc-occlusion: FAIL"; exit 1
fi
echo "   negative control: $(grep '^FAIL' "$D/neg")"
echo "RESULT mc-occlusion: ok"
