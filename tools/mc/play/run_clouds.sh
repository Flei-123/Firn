#!/usr/bin/env bash
# tools/mc/play/run_clouds.sh [off|gl|vk] -- clouds of the overworld under the official 1.20.1 server: the same view from just
# below the cloud level with clouds and with MCPLAY_CLOUDS=off must differ. `off` is the negative control (both without
# clouds, must fail); `gl` / `vk` run on the OpenGL / Vulkan back end. Prints `RESULT mc-play-clouds: ok|FAIL`.
set -uo pipefail
GATE=mc-play-clouds
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
CLOUDS=fancy
[ "$MODE" = off ] && CLOUDS=off
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
# the sky part of the picture, above the hotbar and the held item
BOX="0 0 640 250"

scene() {
    cmd "setblock 0 179 0 minecraft:stone"
    cmd "tp WorldA 0.5 180 0.5 0 -25"
}

world_up
session_shot clear MCPLAY_CLOUDS=off
session_shot cloudy MCPLAY_CLOUDS=$CLOUDS
N=$(python3 -I tools/mc/play/png_diff.py "$W/clear.png" "$W/cloudy.png" $BOX)
echo "  pixels changed by the clouds: $N"
[ "$N" -gt 4000 ] || bad "no clouds in the sky"
grep -E 'mcplay: (clouds|frame_stats)' "$W/cloudy.out" | tail -2
finish
