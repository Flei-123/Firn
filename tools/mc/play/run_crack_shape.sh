#!/usr/bin/env bash
# tools/mc/play/run_crack_shape.sh [gl|vk] -- the cracks of another player's digging lie on the block's shape: a second client
# digs a bottom slab of the official 1.20.1 server, the first one watches. No crack pixel may fall above the slab, where a
# whole cube would have been. Prints `RESULT mc-play-crack-shape: ok|FAIL`.
set -uo pipefail
GATE=mc-play-crack-shape
MODE=${1:-cpu}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
BOT=""; BOT_X=""
bot_cleanup() { [ -n "$BOT" ] && kill "$BOT" 2>/dev/null; [ -n "$BOT_X" ] && kill "$BOT_X" 2>/dev/null; world_cleanup; }
trap bot_cleanup EXIT
world_up
client_up 150
sleep 3
shot empty
cmd "setblock 0 -59 3 minecraft:stone_slab[type=bottom]"
sleep 4
shot slab
BDN=$(bash tools/mc/pick_display.sh 200 100)
Xvfb :$BDN -screen 0 640x400x24 >"$W/xvfb2.log" 2>&1 & BOT_X=$!
bash tools/mc/wait_display.sh $BDN
MCPLAY_AUDIO=0 MCPLAY_RUN_S=90 MCPLAY_VIEW=2 MCPLAY_FPS=10 MCPLAY_W=320 MCPLAY_H=200 MCPLAY_BOT_DIG_X=0 MCPLAY_BOT_DIG_Y=-59 \
    MCPLAY_BOT_DIG_Z=3 MCPLAY_BOT_DIG_MS=60000 MCPLAY_BOT_GO_FILE="$W/go" DISPLAY=:$BDN "$W/mcplay" 127.0.0.1 "$PORT" Digger > "$W/b.out" 2>&1 & BOT=$!
for i in $(seq 1 90); do grep -q "Digger joined the game" "$W/server.log" && break; sleep 1; done
cmd "gamemode survival Digger"
# behind the watcher, so only the cracks change in his picture
cmd "tp Digger 0.5 -60 -0.5 0 0"
sleep 4
shot before
touch "$W/go"
for i in $(seq 1 30); do grep -q 'dig_bot action=' "$W/b.out" && break; sleep 1; done
sleep 4
shot digging
# prints: pixels of the slab, cracked pixels on it, cracked pixels above it
read -r SLAB ON ABOVE < <(python3 -I - "$W" <<'PY'
import sys
from PIL import Image, ImageChops
load = lambda n: Image.open(f"{sys.argv[1]}/{n}.png").convert("L")
empty, slab, before, dig = (load(n) for n in ("empty", "slab", "before", "digging"))
# the upper half of the picture holds the slab and the sky behind it; the hand and the hotbar are below
box = (0, 0, empty.width, empty.height * 2 // 3)
shape = ImageChops.difference(empty, slab).crop(box).point(lambda v: 255 if v > 20 else 0)
crack = ImageChops.subtract(before, dig).crop(box).point(lambda v: 255 if v > 20 else 0)
left, top, right, bottom = shape.getbbox() or (0, 0, 0, 0)
on = crack.crop((left, top, right, bottom)).histogram()[255]
above = crack.crop((left - 4, max(0, top - (bottom - top)), right + 4, max(0, top - 2))).histogram()[255]
print(shape.histogram()[255], on, above)
PY
)
echo "  slab pixels=$SLAB cracked on the slab=$ON above it=$ABOVE"
[ "${SLAB:-0}" -gt 200 ] || bad "the slab is not on the screen"
[ "${ON:-0}" -gt 20 ] || bad "no crack from the other player"
[ "${ABOVE:-99}" -le 3 ] || bad "the crack is painted where the slab is not"
finish
