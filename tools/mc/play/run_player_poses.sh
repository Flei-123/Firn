#!/usr/bin/env bash
# tools/mc/play/run_player_poses.sh [off|gl|vk] -- a second player on the official 1.20.1 server glides with an elytra,
# swims, sleeps in a bed and spins with a riptide trident; mcplay must draw each. The player glows red, so the outline
# gives the shape on screen: tall when standing, wide when lying. `off` leaves him standing and must fail.
# Prints `RESULT mc-play-player-poses: ok|FAIL`.
set -uo pipefail
GATE=mc-play-player-poses
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
WORLD_PROPS='allow-flight=true'
BOT_PID=""
pose_cleanup() { exec 4>&- 2>/dev/null; [ -n "$BOT_PID" ] && kill "$BOT_PID" 2>/dev/null; world_cleanup; }
trap pose_cleanup EXIT
RED='r > 240 and 70 < g < 100 and 70 < b < 100' # the outline: chat colour red

# "<width> <height>" of the red pixels' bounding box
shape() { python3 -I -c '
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
px = im.load()
hits = [(x, y) for x in range(im.width) for y in range(im.height)
        if px[x, y][0] > 240 and 70 < px[x, y][1] < 100 and 70 < px[x, y][2] < 100]
xs, ys = [p[0] for p in hits], [p[1] for p in hits]
print(max(xs) - min(xs), max(ys) - min(ys)) if hits else print(0, 0)' "$W/$1.png"; }
bot() { [ "$MODE" = off ] || echo "$*" >&4; }
# expect <shot> <tall|wide>
expect() {
    local w h
    shot "$1"
    read -r w h <<< "$(shape "$1")"
    echo "  $1: outline ${w}x${h}"
    if [ "$2" = tall ]; then [ "$h" -gt "$w" ] || bad "$1: not upright"; else [ "$w" -gt "$h" ] || bad "$1: not lying (${w}x${h})"; fi
}
said() { grep -q "mcplay: player pose $1" "$W/a.out" || bad "$1 was not drawn"; }

world_up
client_up 150
cmd "team add reds"
cmd "team modify reds color red"
mkfifo "$W/bot"; exec 4<>"$W/bot"
node tools/mc/play/pose_bot.cjs "$PORT" < "$W/bot" > "$W/bot.out" 2>&1 & BOT_PID=$!
for i in $(seq 1 30); do grep -q "Poser joined the game" "$W/server.log" && break; sleep 1; done
grep -q "Poser joined the game" "$W/server.log" || { cat "$W/bot.out"; die "the second client did not join"; }
cmd "team join reds Poser"
cmd "effect give Poser minecraft:glowing infinite 0 true"
cmd "tp Poser 0.5 -60 4.5 90 0"
sleep 4
expect standing tall

cmd "item replace entity Poser armor.chest with minecraft:elytra"
cmd "tp Poser 0.5 -59 4.5 90 0"
sleep 1
bot fly
sleep 2
expect gliding wide
said elytra
grep -q "mcplay: entity decor name " "$W/a.out" || bad "no name tag over the player"
bot stop
cmd "tp Poser 0.5 -60 4.5 90 0"
cmd "item replace entity Poser armor.chest with minecraft:air"

cmd "fill -3 -60 3 3 -58 6 minecraft:water"
sleep 1
bot swim
sleep 3
expect swimming wide
bot stop

cmd 'item replace entity Poser weapon.mainhand with minecraft:trident{Enchantments:[{id:"minecraft:riptide",lvl:3s}]}'
sleep 1
bot spin
# the spin lasts one second: shoot as soon as the client draws it
wait_for "mcplay: player pose riptide" 5
expect spinning wide
sleep 2
said riptide

cmd "fill -3 -60 3 3 -58 6 minecraft:air"
cmd "item replace entity Poser weapon.mainhand with minecraft:air"
cmd "setblock 0 -60 4 minecraft:red_bed[facing=east,part=foot]"
cmd "setblock 1 -60 4 minecraft:red_bed[facing=east,part=head]"
cmd "time set 13000"
cmd "tp Poser 0.5 -60 3.5 0 0"
sleep 3
bot sleep 1 -60 4
sleep 3
expect sleeping wide
said sleeping
finish
