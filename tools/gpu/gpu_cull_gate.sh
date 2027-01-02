#!/usr/bin/env bash
# tools/gpu/gpu_cull_gate.sh [firnc] -- the card culled opaque list draws the same picture as the CPU commands; plus
# the negative control (card path never switched on must fail).
set -u
cd "$(dirname "$0")/../.."
FIRNC=${1:-${FIRNC:-compiler/target/release/firnc}}
export FIRNLIB="$(pwd)/lib"
[ -e /usr/lib/x86_64-linux-gnu/libEGL.so.1 ] || { echo "   SKIP: no libEGL.so.1"; exit 0; }
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
"$FIRNC" -o "$D/gate" tools/gpu/gpu_cull_gate.fi 2>"$D/err" || { echo "   FAIL: gpu_cull_gate.fi does not compile"; head -5 "$D/err"; echo "RESULT mc-gpu-cull: FAIL"; exit 1; }
env -u DISPLAY -u EGL_PLATFORM timeout 600 "$D/gate" || { echo "RESULT mc-gpu-cull: FAIL"; exit 1; }
env -u DISPLAY -u EGL_PLATFORM GPU_CULL_GATE_BREAK=1 timeout 600 "$D/gate" >"$D/neg" 2>&1
if ! grep -q '^FAIL opaque list compiled or patched\|^FAIL card drew nothing' "$D/neg"; then
    echo "   FAIL: negative control did not fail as expected"; tail -3 "$D/neg"; echo "RESULT mc-gpu-cull: FAIL"; exit 1
fi
echo "   negative control: $(grep '^FAIL' "$D/neg")"
echo "RESULT mc-gpu-cull: ok"
