#!/usr/bin/env bash
# tools/gpu/layer_gate.sh [firnc] -- the retained quad layer of the GL back end (clouds) draws the picture of freshly emitted
# quads at every step of the drift; negative control: a layer that stays put must fail "picture differs".
set -u
cd "$(dirname "$0")/../.."
FIRNC=${1:-${FIRNC:-compiler/target/release/firnc}}
export FIRNLIB="$(pwd)/lib"
[ -e /usr/lib/x86_64-linux-gnu/libEGL.so.1 ] || { echo "   SKIP: no libEGL.so.1"; exit 0; }
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
"$FIRNC" -o "$D/gate" tools/gpu/layer_gate.fi 2>"$D/err" || { echo "   FAIL: layer_gate.fi does not compile"; head -5 "$D/err"; echo "RESULT mc-quad-layer: FAIL"; exit 1; }
env -u DISPLAY -u EGL_PLATFORM timeout 600 "$D/gate" || { echo "RESULT mc-quad-layer: FAIL"; exit 1; }
env -u DISPLAY -u EGL_PLATFORM LAYER_GATE_BREAK=1 timeout 600 "$D/gate" >"$D/neg" 2>&1
if ! grep -q '^FAIL picture differs' "$D/neg"; then
    echo "   FAIL: negative control did not fail as expected"; tail -3 "$D/neg"; echo "RESULT mc-quad-layer: FAIL"; exit 1
fi
echo "   negative control: $(grep '^FAIL' "$D/neg")"
echo "RESULT mc-quad-layer: ok"
