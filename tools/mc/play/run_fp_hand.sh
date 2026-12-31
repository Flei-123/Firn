#!/usr/bin/env bash
# tools/mc/play/run_fp_hand.sh -- the first person hand of mcplay against the official 1.20.1 server: empty arm, block, tool,
# off hand, eating, drawn bow and map. Each picture must show something that is not grass in the hand's corner.
# Negative control: HAND_CLIENT_ENV=MCPLAY_HAND=0 must give "FAIL  empty hand not drawn". Start it via heavy (java server).
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-fp-hand
. tools/mc/play/move_env.sh
build_mcplay
# easy: on peaceful the food bar refills at once and nothing could be eaten
start_server creative difficulty=easy
start_display
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
[ -f "$MC_VANILLA_JAR" ] || fail "missing $MC_VANILLA_JAR (tools/mcclient/fetch_client.sh)"
start_client PHand 120 ${HAND_CLIENT_ENV:-}
sleep 8
say_server "tp PHand 0.5 -60 0.5 0 0"
sleep 3

# pixels in the right hand's (x >= 380) or left hand's corner, above the hot bar, that are neither grass nor sky
corner() {
    python3 -I - "$W/$1.png" "$2" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
box = (400, 185, 640, 315) if sys.argv[2] == "right" else (0, 185, 220, 315)
n = sum(1 for r, g, b in im.crop(box).getdata() if not (g > r + 8 and g > b + 8))
print(n)
PY
}
# expect <picture> <side> <min pixels> <what>
expect() {
    shot "$1"
    local n; n=$(corner "$1" "$2")
    echo "  $1: $n pixels"
    [ "$n" -ge "$3" ] || bad "$4 not drawn ($n pixels)"
}
hold() { say_server "item replace entity PHand $1 with minecraft:$2"; sleep 2; }

expect empty right 1500 "empty hand"
hold weapon.mainhand stone;         expect block right 1500 "held block"
hold weapon.mainhand diamond_sword; expect sword right 600 "held sword"
hold weapon.offhand torch;          expect offhand left 300 "off hand item"
say_server "item replace entity PHand weapon.offhand with minecraft:air"
hold weapon.mainhand shield;        expect shield right 1500 "held shield"
say_server "gamemode survival PHand"
hold weapon.mainhand bow
say_server "give PHand minecraft:arrow 5"
say_server "tp PHand 0.5 -60 0.5 0 0"
sleep 2
WIN=$(xdotool search --name mcplay 2>/dev/null | head -1)
xdotool mousemove 320 180 mousedown 3; sleep 2; expect bow right 300 "drawn bow"; xdotool mouseup 3
say_server "effect give PHand minecraft:hunger 8 200 true"
hold weapon.mainhand apple
sleep 8
expect apple right 300 "held apple"
xdotool mousedown 3; sleep 0.9; shot eating; xdotool mouseup 3
# the apple moves to the middle of the screen while it is eaten
python3 -I - "$W/apple.png" "$W/eating.png" <<'PY' || bad "eating not animated"
import sys
from PIL import Image
def red(path):
    return sum(1 for r, g, b in Image.open(path).convert("RGB").crop((220, 180, 420, 315)).getdata() if r > 60 and r > g * 2)
a, b = red(sys.argv[1]), red(sys.argv[2])
print(f"  apple red in the middle: held {a}, eaten {b}")
sys.exit(0 if b > a + 500 else 1)
PY
hold weapon.mainhand filled_map;    expect map right 2000 "map in both hands"
# looking down raises the map and shows both arms
say_server "tp PHand 0.5 -60 0.5 0 60"
sleep 2
expect mapdown right 3000 "raised map"
wait $MC_PID; MC_PID=""
grep -q "mcplay: default skin " "$W/run.out" || bad "no default skin from the jar"
grep -q "mcplay: hand arms=[1-9]" "$W/run.out" || bad "no arm quads"
finish
