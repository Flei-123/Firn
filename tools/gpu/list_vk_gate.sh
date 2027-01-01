#!/usr/bin/env bash
# tools/gpu/list_vk_gate.sh [firnc] -- Vulkan pool pages and retained draw lists (list_vk_gate.fi), lavapipe.
set -u
cd "$(dirname "$0")/../.."
FIRNC=${1:-${FIRNC:-compiler/target/release/firnc}}
export FIRNLIB="$(pwd)/lib"
[ -e /usr/lib/x86_64-linux-gnu/libvulkan.so.1 ] || { echo "   SKIP: no libvulkan.so.1"; exit 0; }
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
"$FIRNC" -o "$D/gate" tools/gpu/list_vk_gate.fi 2>"$D/err" || { echo "   FAIL: list_vk_gate.fi does not compile"; head -5 "$D/err"; echo "RESULT mc-drawlist-vk: FAIL"; exit 1; }
for single in 0 1; do
    extra=""; [ "$single" = 1 ] && extra="LIST_GATE_SINGLE=1"
    env $extra timeout 600 "$D/gate"; rc=$?
    [ "$rc" -eq 4 ] && { echo "   SKIP: no Vulkan device"; exit 0; }
    [ "$rc" -eq 0 ] || { echo "RESULT mc-drawlist-vk: FAIL"; exit 1; }
done
env LIST_GATE_BREAK=1 timeout 600 "$D/gate" >"$D/neg" 2>&1
if ! grep -q '^FAIL lists compiled again' "$D/neg"; then
    echo "   FAIL: negative control did not fail as expected"; tail -3 "$D/neg"; echo "RESULT mc-drawlist-vk: FAIL"; exit 1
fi
echo "   negative control: $(grep '^FAIL' "$D/neg")"
echo "RESULT mc-drawlist-vk: ok"
