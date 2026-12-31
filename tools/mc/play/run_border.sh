#!/usr/bin/env bash
# tools/mc/play/run_border.sh -- world border against the official 1.20.1 server: the packets arrive, the player walking east
# stops at the wall (position by the server), the force field is drawn and turns red while the border shrinks, the screen edge
# is red near it. Negative control: BORDER_CLIENT_ENV=MCPLAY_BORDER_OFF=1 must give "FAIL  walked through the border".
# Start it via heavy (java server).
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-border
. tools/mc/play/move_env.sh
build_mcplay
start_server creative
start_display
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
[ -f "$MC_VANILLA_JAR" ] || fail "missing $MC_VANILLA_JAR (tools/mcclient/fetch_client.sh)"
# with decimals: the command moves whole coordinates to the block centre
say_server "worldborder center 0.0 0.0"
say_server "worldborder set 20"
start_client PEdge 100 ${BORDER_CLIENT_ENV:-}
sleep 8
say_server "tp PEdge 2.5 -60 0.5 -90 0"
sleep 3
shot field
WIN=$(xdotool search --name mcplay 2>/dev/null | head -1)
xdotool windowactivate "$WIN" 2>/dev/null
xdotool keydown w; sleep 5; xdotool keyup w
sleep 2
shot wall
pos_x() { local n; n=$(wc -l < "$W/server.log"); say_server "data get entity PEdge Pos"; sleep 2; tail -n +"$n" "$W/server.log" | grep -oE "\[-?[0-9.]+d" | tail -1 | tr -d '[d'; }
X=$(pos_x)
echo "  x at the wall: $X (border at 10, player half width 0.3)"
python3 -I -c "import sys; x=float('${X:-999}'); sys.exit(0 if 9.6 < x <= 9.7001 else 1)" || bad "walked through the border (x=$X)"
say_server "worldborder set 14 30"
sleep 3
shot shrink
wait $MC_PID; MC_PID=""
grep -q "mcplay: border size=20 " "$W/run.out" || bad "no border packet"
grep -q "mcplay: border size=.* to=14 " "$W/run.out" || bad "no shrink packet"
grep -qE "mcplay: border quads=[1-9]" "$W/run.out" || bad "force field not drawn"
# red share of the lower left corner: higher next to the wall than 7 blocks from it
python3 -I - "$W/field.png" "$W/wall.png" <<'PY' || bad "no red warning at the screen edge"
import sys
from PIL import Image
def redness(path):
    px = list(Image.open(path).convert("RGB").crop((0, 260, 60, 320)).getdata())
    return sum(r - g for r, g, b in px) / len(px)
a, b = redness(sys.argv[1]), redness(sys.argv[2])
print(f"  corner red-green: away {a:.1f}, at the wall {b:.1f}")
sys.exit(0 if b > a + 8 else 1)
PY
finish
