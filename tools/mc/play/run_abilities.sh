#!/usr/bin/env bash
# tools/mc/play/run_abilities.sh -- flying, spectator, camera and item cooldown against the official 1.20.1 server.
# Negative control: ABILITIES_CLIENT_ENV="MCPLAY_ABILITIES_OFF=1 MCPLAY_COOLDOWN_OFF=1" must give FAIL lines for the
# spectator, the camera and the cooldown. Start it via heavy (java server).
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-abilities
. tools/mc/play/move_env.sh
build_mcplay
start_server creative
start_display
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
[ -f "$MC_VANILLA_JAR" ] || fail "missing $MC_VANILLA_JAR (tools/mcclient/fetch_client.sh)"
start_client PAb 115 ${ABILITIES_CLIENT_ENV:-}
sleep 8
say_server "tp PAb 0.5 -60 0.5 0 0"
sleep 3
WIN=$(xdotool search --name mcplay 2>/dev/null | head -1)
xdotool windowactivate "$WIN" 2>/dev/null
# query <data path>: the value the server has for the player
query() { local n; n=$(wc -l < "$W/server.log"); say_server "data get entity PAb $1"; sleep 2; tail -n +"$n" "$W/server.log" | grep "entity data" | tail -1 | sed 's/.*entity data: //'; }
height() { query Pos | tr -d '[]d' | cut -d, -f2; }
check() { python3 -I -c "import sys; y=float(sys.argv[1] or 'nan'); sys.exit(0 if $2 else 1)" "$1"; }

# two quick presses, then up; on a loaded host a slow frame may miss the 7 ticks between them, so try again
for _ in 1 2 3 4 5; do
    bash tools/mc/play/double_jump.sh
    F=$(query abilities.flying)
    [ "$F" = "1b" ] && break
done
xdotool keydown space; sleep 1; xdotool keyup space
sleep 1
Y=$(height)
echo "  after double tap: y=$Y flying=$F"
check "$Y" "y > -58" && [ "$F" = "1b" ] || bad "not flying (y=$Y flying=$F)"

say_server "gamemode spectator PAb"
say_server "tp PAb 0.5 -60 0.5 0 0"
sleep 3
xdotool keydown shift; sleep 2; xdotool keyup shift
sleep 2
Y=$(height)
echo "  spectator going down: y=$Y"
check "$Y" "y < -63" || bad "spectator does not pass through the ground (y=$Y)"

say_server "tp PAb 0.5 -60 0.5 0 0"
say_server 'summon minecraft:armor_stand 0.5 -40 6.5 {NoGravity:1b,Invisible:1b,Rotation:[0f,80f],Tags:["eye"]}'
sleep 3
shot own
say_server "spectate @e[tag=eye,limit=1] PAb"
sleep 3
shot through
# looking down from the stand the sky at the top of the picture becomes ground
python3 -I - "$W/own.png" "$W/through.png" <<'PY' || bad "camera does not follow set_camera"
import sys
from PIL import Image
def ground(path):
    px = list(Image.open(path).convert("RGB").crop((0, 0, 640, 100)).getdata())
    return sum(1 for r, g, b in px if g > r + 8 and g > b + 8) / len(px)
a, b = ground(sys.argv[1]), ground(sys.argv[2])
print(f"  ground at the top: own eyes {a:.2f}, through the stand {b:.2f}")
sys.exit(0 if a < 0.1 and b > 0.8 else 1)
PY

# back in creative the ground holds again; the client's own log, because the server would pull him back up
say_server "gamemode creative PAb"
say_server "tp PAb 0.5 -60 0.5 0 0"
sleep 3
SEEN=$(wc -l < "$W/run.out")
xdotool keydown shift; sleep 2; xdotool keyup shift
LOWEST=$(tail -n +"$SEEN" "$W/run.out" | grep -o "poslog .* y=-\?[0-9]*" | sed 's/.* y=//' | sort -n | head -1)
echo "  creative after spectator, going down: lowest y=$LOWEST mm"
[ "${LOWEST:--99999}" -ge -60001 ] || bad "falls through the ground after spectator mode ($LOWEST mm)"

say_server "gamemode survival PAb"
say_server "tp PAb 0.5 -60 0.5 0 -90"
say_server "item replace entity PAb hotbar.0 with minecraft:ender_pearl 16"
sleep 3
xdotool mousemove 320 180
shot ready
xdotool mousedown 3; sleep 0.1; xdotool mouseup 3
# the shade lasts one second: take the picture as soon as the count of the thrown stack and the packet are in
for _ in $(seq 100); do grep -q "mcplay: cooldown item=[0-9]* ticks=20" "$W/run.out" && break; sleep 0.02; done
sleep 0.15
shot cooling
python3 -I - "$W/ready.png" "$W/cooling.png" <<'PY' || bad "no cooldown shade on the hotbar slot"
import sys
from PIL import Image
# hotbar slot 0 at GUI scale 1
def light(path):
    px = list(Image.open(path).convert("L").crop((232, 341, 248, 357)).getdata())
    return sum(px) / len(px)
a, b = light(sys.argv[1]), light(sys.argv[2])
print(f"  slot brightness: ready {a:.1f}, cooling {b:.1f}")
sys.exit(0 if b > a + 10 else 1)
PY
wait $MC_PID; MC_PID=""
grep -qE "mcplay: cooldown item=[0-9]+ ticks=20" "$W/run.out" || bad "no cooldown packet"
grep -q "mcplay: abilities mayfly=true" "$W/run.out" || bad "no abilities packet"
grep -q "mcplay: camera entity=[0-9]" "$W/run.out" || bad "no set_camera packet"
finish
