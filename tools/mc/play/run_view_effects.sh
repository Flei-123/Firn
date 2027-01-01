#!/usr/bin/env bash
# tools/mc/play/run_view_effects.sh [off|gl|vk] -- on the official 1.20.1 server: nausea warps the view, darkness closes a
# black fog, a ridden horse shows its hearts instead of the food bar and a jump bar charges. `off` gets no effects and no
# horse and must fail. Prints `RESULT mc-play-view-effects: ok|FAIL`.
set -uo pipefail
GATE=mc-play-view-effects
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
WORLD_PROPS='spawn-animals=true' # or the horse is removed at once
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
run() { [ "$MODE" = off ] || cmd "$1"; }

# differing <shot a> <shot b> <x0> <y0> <x1> <y1>: pixels of that box that clearly differ
differing() { python3 -I -c '
import sys
from PIL import Image, ImageChops
box = tuple(int(v) for v in sys.argv[3:7])
a, b = (Image.open(p).convert("RGB").crop(box) for p in sys.argv[1:3])
print(sum(1 for p in ImageChops.difference(a, b).getdata() if max(p) > 40))' "$W/$1.png" "$W/$2.png" "${@:3}"; }
check() { echo "  $1 = $2"; [ "$2" -ge "$3" ] || bad "$1: $2, need $3"; }

world_up
client_up 120
command -v xdotool >/dev/null || die "missing tool: xdotool"
cmd "fill -6 -60 8 6 -57 8 minecraft:stone"
for x in -4 0 4; do cmd "fill $x -60 8 $x -57 8 minecraft:red_wool"; done
sleep 4
shot plain
run "effect give WorldA minecraft:nausea 60 0 true"
sleep 10
shot nausea
check "pixels warped by nausea" "$(differing plain nausea 0 0 640 250)" 8000
cmd "effect clear WorldA"
sleep 3
run "effect give WorldA minecraft:darkness 60 0 true"
sleep 4
shot darkness
check "black pixels in darkness" "$(count darkness 'r + g + b < 40')" 40000
cmd "effect clear WorldA"
sleep 3

cmd "gamemode survival WorldA"
sleep 2
shot walking
run "summon minecraft:horse 0.5 -60 0.5 {Tame:1b,SaddleItem:{id:\"minecraft:saddle\",Count:1b},Health:40f,Attributes:[{Name:\"minecraft:generic.max_health\",Base:40.0}],Tags:[\"h\"]}"
sleep 1
run "ride WorldA mount @e[tag=h,limit=1]"
sleep 3
shot riding
check "hud pixels changed on the horse" "$(differing walking riding 320 285 520 330)" 300
xdotool mousemove 320 180 keydown space
sleep 0.7
shot jumping
xdotool keyup space
check "jump bar pixels while charging" "$(differing riding jumping 228 328 412 340)" 150
finish
