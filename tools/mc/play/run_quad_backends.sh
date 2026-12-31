#!/usr/bin/env bash
# tools/mc/play/run_quad_backends.sh [off] -- the quad stage on all three picture paths: the same block entity models of the
# official 1.20.1 server seen by the CPU, OpenGL and Vulkan back ends must give the same picture. `off` is the negative
# control: the Vulkan client draws no models and must fail. Prints `RESULT mc-play-quad-backends: ok|FAIL`.
set -uo pipefail
GATE=mc-play-quad-backends
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
# Only the band with the models is compared: the far ground at the horizon differs between rasterisers without any quad.
BOX="0 165 640 300"
MAX_DIFF=${MAX_DIFF:-1500}

scene() {
    cmd "setblock 2 -60 4 minecraft:chest[facing=north]"
    cmd "setblock 1 -60 4 minecraft:ender_chest[facing=north]"
    cmd "setblock -1 -60 4 minecraft:chest[facing=north,type=left]"
    cmd "setblock 0 -60 4 minecraft:chest[facing=north,type=right]"
    cmd "setblock -2 -60 4 minecraft:lime_shulker_box"
    cmd "setblock 2 -60 3 minecraft:red_bed[facing=east,part=foot]"
    cmd "setblock 3 -60 3 minecraft:red_bed[facing=east,part=head]"
}

world_up
session_shot cpu MCPLAY_GL=0
session_shot gl MCPLAY_GL=1
if [ "$MODE" = off ]; then session_shot vk MCPLAY_GFX=vk MCPLAY_BLOCK_MODELS=0; else session_shot vk MCPLAY_GFX=vk; fi
for p in gl vk; do
    N=$(python3 -I tools/mc/play/png_diff.py "$W/cpu.png" "$W/$p.png" $BOX)
    echo "  cpu vs $p: $N differing pixels (max $MAX_DIFF)"
    [ "$N" -le "$MAX_DIFF" ] || bad "the $p picture differs from the CPU picture"
done
grep -E 'mcplay: (gfx|block models ready)' "$W/vk.out" | head -3
finish
