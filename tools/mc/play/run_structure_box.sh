#!/usr/bin/env bash
# tools/mc/play/run_structure_box.sh [gl|vk] -- the outline of a structure block on the official 1.20.1 server: nothing for a
# creative player who is no operator (the counter check), the box for an operator, elsewhere once it is turned.
# Prints `RESULT mc-play-structure-box: ok|FAIL`.
set -uo pipefail
GATE=mc-play-structure-box
MODE=${1:-cpu}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
world_up
client_up 120
LINE='abs(r - g) < 6 and abs(g - b) < 6 and 200 < r < 245'
block() { cmd "setblock 0 -60 5 minecraft:structure_block{mode:\"SAVE\",posX:1,posY:1,posZ:0,sizeX:3,sizeY:2,sizeZ:3,rotation:\"$1\"}"; }
cmd "setblock 0 -60 5 minecraft:air"
block NONE
sleep 5
shot plain
cmd "op WorldA"
sleep 5
shot operator
block CLOCKWISE_180
sleep 5
shot turned
PLAIN=$(count plain "$LINE")
SHOWN=$(count operator "$LINE")
MOVED=$(python3 -I -c 'import sys
from PIL import Image, ImageChops
a, b = (Image.open(p).convert("L") for p in sys.argv[1:3])
print(ImageChops.difference(a, b).point(lambda v: 255 if v > 30 else 0).histogram()[255])' "$W/operator.png" "$W/turned.png")
echo "  line pixels: no operator=$PLAIN operator=$SHOWN, changed by turning=$MOVED"
[ $((SHOWN - PLAIN)) -gt 100 ] || bad "the operator does not see the box"
[ "$MOVED" -gt 150 ] || bad "turning the structure does not move the box"
finish
