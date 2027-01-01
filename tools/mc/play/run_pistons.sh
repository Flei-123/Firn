#!/usr/bin/env bash
# tools/mc/play/run_pistons.sh [on|off|gl|vk] -- a sticky piston of the official 1.20.1 server pushes wool; the client runs the
# stroke from the block action and draws the blocks on the way. A stroke lasts two ticks, which a loaded host may not draw at
# all, so the client holds it half way (MCPLAY_PISTON_HOLD=1): the wool then reaches half a block further back than where the
# server put it. `off` (MCPLAY_PISTONS=0) is the negative control. Prints `RESULT mc-play-pistons: ok|FAIL`.
set -uo pipefail
GATE=mc-play-pistons
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
export MCPLAY_PISTON_HOLD=1
[ "$MODE" = off ] && export MCPLAY_PISTONS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
world_up
client_up 90
# lime_right <png>: the rightmost screen column with lime wool, 0 without any
lime_right() {
    python3 -I -W ignore::DeprecationWarning -c 'import sys; from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB"); w = im.width
xs = [i % w for i, (r, g, b) in enumerate(im.getdata()) if g > 80 and r > 40 and r < g * 3 // 4 and b < g // 3]
print(max(xs) if xs else 0)' "$W/$1.png"
}
# the reference: the wool where the push will put it, drawn as an ordinary block (east is on the left of the screen)
cmd "setblock 3 -60 4 minecraft:lime_wool"
sleep 3
shot final
cmd "setblock 3 -60 4 minecraft:air"
cmd "setblock 1 -60 4 minecraft:sticky_piston[facing=east]"
cmd "setblock 2 -60 4 minecraft:lime_wool"
sleep 3
cmd "setblock 0 -60 4 minecraft:redstone_block"
wait_for 'piston stroke kind=0' 20 || bad "no extending stroke on the client"
cmd "execute if block 3 -60 4 minecraft:lime_wool run say PUSHED"
sleep 4
shot pushed
FINAL=$(lime_right final)
HELD=$(lime_right pushed)
echo "  rightmost lime column: at rest=$FINAL held half way=$HELD"
grep -q 'PUSHED' "$W/server.log" || bad "the server did not push the wool"
[ "$FINAL" -gt 20 ] || bad "no lime wool in the reference picture"
[ "$HELD" -gt $((FINAL + 15)) ] || bad "the carried block was not drawn on its way"
cmd "setblock 0 -60 4 minecraft:air"
wait_for 'piston stroke kind=1' 20 || bad "no retracting stroke on the client"
finish
