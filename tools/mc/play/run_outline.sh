#!/usr/bin/env bash
# tools/mc/play/run_outline.sh [off|gl|vk] -- the selection outline follows the block's shape: stairs and a wall sign under the
# crosshair, black lines in the picture. `off` is the negative control (looking at the sky, no outline) and must FAIL.
# Prints `RESULT mc-play-outline: ok|FAIL`.
set -uo pipefail
GATE=mc-play-outline
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

black() { python3 -I -c 'import sys; from PIL import Image; print(sum(1 for p in Image.open(sys.argv[1]).convert("RGB").crop((170, 60, 470, 300)).getdata() if sum(p) < 20))' "$W/$1.png"; }

# aim <name> <pitch> <block state>: looks at the block placed in front of the player and takes the picture
aim() {
    local pitch=$2
    [ "$MODE" = off ] && pitch=-60
    cmd "setblock 0 -60 2 $3"
    cmd "tp WorldA 0.5 -60 0.5 0 $pitch"
    sleep 12
    shot "$1"
    local n; n=$(black "$1")
    echo "  $1: black=$n"
    [ "$n" -gt 150 ] || bad "no outline around $1"
}

world_up
client_up 90
aim stairs 45 "minecraft:oak_stairs[facing=south]"
aim sign 42 "minecraft:oak_sign[rotation=8]"
finish
