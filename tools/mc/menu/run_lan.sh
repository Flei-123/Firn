#!/usr/bin/env bash
# tools/mc/menu/run_lan.sh -- the multiplayer screen lists a world announced on the LAN and Join connects to the announced port
# (official 1.20.1 server). Negative control: an announcement to another multicast group does not show up.
# Needs MC_VANILLA_JAR (+ assets), java, Xvfb, xdotool, python3 + Pillow, multicast on loopback. Prints `RESULT mc-lan: ok`.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/testkit/firnc.sh
. tools/mc/menu/gate_env.sh
fail() { echo "  FAIL  $1"; echo "RESULT mc-lan: FAIL"; exit 1; }
for t in Xvfb java xdotool xwd python3; do command -v $t >/dev/null || fail "missing tool: $t"; done
$FIRNC -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
mkdir -p "$W/srv"
MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 || fail "server download"
echo "eula=true" > "$W/srv/eula.txt"
PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("",0));print(s.getsockname()[1])')
printf 'server-port=%s\nonline-mode=false\nlevel-type=minecraft\\:flat\ngenerate-structures=false\nview-distance=3\n' "$PORT" > "$W/srv/server.properties"
( cd "$W/srv" && exec "${JAVA:-/usr/bin/java}" -Xmx1G -Xms256M -jar server.jar nogui < /dev/null > "$W/server.log" 2>&1 ) &
SRV_PID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
grep -q 'Done (' "$W/server.log" || { tail -10 "$W/server.log"; fail "server did not start"; }
menu_xvfb
printf 'name=LanBot\nprotocol=763\nview=3\n' > "$W/m.cfg"
export MCPLAY_CONFIG="$W/m.cfg"

# $1 = out name, $2 = multicast group of the announcement
run() {
  python3 -I tools/mc/menu/lan_announce.py GateLan "$PORT" 40 "$2" & AN=$!
  MCPLAY_RUN_S=15 "$W/mcplay" > "$W/$1.out" 2>&1 & PID=$!
  WIN=$(win) || fail "$1: no menu window"
  xdotool windowfocus "$WIN" 2>/dev/null; xdotool mousemove --window "$WIN" 5 5; sleep 2
  click "$WIN" 426 284; sleep 4
  shot "$WIN" "$1"
  click "$WIN" 426 92; click "$WIN" 218 396
}
run other 224.0.2.61
sleep 4; grep -q 'LanBot joined the game' "$W/server.log" && bad "negative control: joined although nothing was announced on the LAN group"
kill "$PID" "$AN" 2>/dev/null; wait "$PID" "$AN" 2>/dev/null
run lan 224.0.2.60
for i in $(seq 1 30); do grep -q 'LanBot joined the game' "$W/server.log" && break; sleep 1; done
grep -q 'LanBot joined the game' "$W/server.log" || bad "no join through the LAN row"
kill "$PID" "$AN" 2>/dev/null; wait "$PID" 2>/dev/null
[ $ERR -eq 0 ] && echo "RESULT mc-lan: ok" || echo "RESULT mc-lan: FAIL"
exit $ERR
