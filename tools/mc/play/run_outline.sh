#!/usr/bin/env bash
# tools/mc/play/run_outline.sh [off|gl|vk] -- the selection outline follows the block's shape: stairs and a wall sign under the
# crosshair, translucent black lines in the picture. `off` is the negative control (looking at the sky, no outline) and must FAIL.
# Prints `RESULT mc-play-outline: ok|FAIL`.
set -uo pipefail
GATE=mc-play-outline
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

# Pixels the outline darkens to 60 percent: the picture with it against the same one with the HUD hidden (F1), which hides the
# outline too.
outlined() {
    python3 -I - "$W/$1.png" "$W/$1_hidden.png" <<'PY'
import sys
from PIL import Image

shown, hidden = (Image.open(p).convert("RGB").crop((170, 60, 470, 300)) for p in sys.argv[1:3])
print(sum(1 for s, h in zip(shown.getdata(), hidden.getdata()) if sum(h) > 60 and 0.5 < sum(s) / sum(h) < 0.7))
PY
}

# aim <name> <pitch> <block state>: looks at the block placed in front of the player and takes the picture
aim() {
    local pitch=$2
    [ "$MODE" = off ] && pitch=-60
    cmd "setblock 0 -60 2 $3"
    cmd "tp WorldA 0.5 -60 0.5 0 $pitch"
    sleep 12
    shot "$1"
    xdotool key F1
    sleep 2
    shot "$1_hidden"
    xdotool key F1
    local n; n=$(outlined "$1")
    echo "  $1: outlined=$n"
    [ "$n" -gt 150 ] || bad "no outline around $1"
}

world_up
client_up 90
aim stairs 45 "minecraft:oak_stairs[facing=south]"
aim sign 42 "minecraft:oak_sign[rotation=8]"
finish
