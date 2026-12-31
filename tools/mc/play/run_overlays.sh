#!/usr/bin/env bash
# tools/mc/play/run_overlays.sh -- carved pumpkin, spyglass and portal swirl against the official 1.20.1 server.
# Negative control: OVERLAYS_CLIENT_ENV=MCPLAY_OVERLAYS_OFF=1 must give FAIL for all three. Start it via heavy.
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-overlays
. tools/mc/play/move_env.sh
build_mcplay
start_server creative
start_display
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
[ -f "$MC_VANILLA_JAR" ] || fail "missing $MC_VANILLA_JAR (tools/mcclient/fetch_client.sh)"
start_client POver 70 ${OVERLAYS_CLIENT_ENV:-}
sleep 8
say_server "tp POver 0.5 -60 0.5 0 0"
sleep 3
WIN=$(xdotool search --name mcplay 2>/dev/null | head -1)
xdotool windowactivate "$WIN" 2>/dev/null
shot plain
say_server "item replace entity POver armor.head with minecraft:carved_pumpkin"
sleep 2
shot pumpkin
say_server "item replace entity POver armor.head with minecraft:air"
say_server "item replace entity POver weapon.mainhand with minecraft:spyglass"
sleep 2
xdotool mousemove 320 180 mousedown 3; sleep 2; shot spyglass; xdotool mouseup 3
say_server "item replace entity POver weapon.mainhand with minecraft:air"
# survival: the server moves a player to the nether only after 4 seconds in the portal
say_server "gamemode survival POver"
say_server "setblock 0 -60 0 minecraft:nether_portal"
sleep 3
shot portal
say_server "setblock 0 -60 0 minecraft:air"
python3 -I - "$W" <<'PY' || ERR=1
import sys
from PIL import Image
w = sys.argv[1]
def mean(name, box):
    px = list(Image.open(f"{w}/{name}.png").convert("RGB").crop(box).getdata())
    return [sum(p[i] for p in px) / len(px) for i in range(3)]
corner, sky = (0, 0, 60, 60), (0, 0, 640, 100)
bad = 0
def check(ok, what, a, b):
    global bad
    print(f"  {what}: plain {[round(v) for v in a]} now {[round(v) for v in b]}")
    if not ok:
        print(f"  FAIL  no {what}")
        bad = 1
a, b = mean("plain", corner), mean("pumpkin", corner)
check(sum(b) < sum(a) * 0.6, "pumpkin blur", a, b)
a, b = mean("plain", corner), mean("spyglass", corner)
check(sum(b) < 30, "spyglass scope", a, b)
a, b = mean("plain", sky), mean("portal", sky)
check(b[0] - b[1] > a[0] - a[1] + 15, "portal swirl", a, b)
sys.exit(bad)
PY
wait $MC_PID; MC_PID=""
finish
