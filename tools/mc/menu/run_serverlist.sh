#!/usr/bin/env bash
# tools/mc/menu/run_serverlist.sh -- multiplayer screen against the official 1.20.1 server (names, icon, coloured description,
# more than eight entries, add, move, edit, direct connection) and "Open to LAN" of an own world.
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
. tools/mc/menu/gate_env.sh
set -uo pipefail
fail() { echo "  FAIL  $1"; echo "RESULT mc-serverlist: FAIL"; exit 1; }
for t in Xvfb java xdotool xwd python3; do command -v $t >/dev/null || fail "missing tool: $t"; done
BIN=${MCPLAY_BIN:-}
if [ -z "$BIN" ]; then BIN="$W/mcplay"; $FIRNC -o "$BIN" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }; fi
CL_PID=""
trap '[ -n "$CL_PID" ] && kill $CL_PID 2>/dev/null; cleanup' EXIT

mkdir -p "$W/srv" "$W/game"
MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 >/dev/null || fail "server download"
echo "eula=true" > "$W/srv/eula.txt"
python3 -I -c 'import sys; from PIL import Image; Image.new("RGB", (64, 64), (255, 0, 255)).save(sys.argv[1])' "$W/srv/server-icon.png"
PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
printf '%s\n' server-ip=127.0.0.1 server-port="$PORT" online-mode=false level-type=minecraft:flat generate-structures=false view-distance=3 \
    'motd=\u00a79BLUEBLUEBLUE \u00a7aGREENGREEN' > "$W/srv/server.properties"
( cd "$W/srv" && exec "${JAVA:-/usr/bin/java}" -Xmx1G -Xms256M -jar server.jar nogui < /dev/null > "$W/server.log" 2>&1 ) &
SRV_PID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
grep -q 'Done (' "$W/server.log" || fail "server did not start"

menu_xvfb
export MCPLAY_CONFIG="$W/m.cfg" MCPLAY_GAME_DIR="$W/game" MCPLAY_WORLDGEN="$W/no-worldgen"
{ printf 'name=ListBot\nprotocol=763\nview=3\n'; for i in 1 2 3 4 5 6 7 8 9; do printf 'server=127.0.0.1:%s\tDead %s\n' "$i" "$i"; done; } > "$MCPLAY_CONFIG"
# line N of the saved list
entry() { grep '^server=' "$MCPLAY_CONFIG" | sed -n "${1}p"; }
# colour NAME R G B: pixels of that colour in the first row of the list
colour() { python3 -I -c 'import sys; from PIL import Image
img = Image.open(sys.argv[1]).convert("RGB").crop((120, 68, 740, 140)); want = tuple(map(int, sys.argv[2:5]))
print(sum(1 for c in img.getdata() if c == want))' "$W/$1.png" "$2" "$3" "$4"; }
TAB=$(printf '\t')

MCPLAY_RUN_S=90 "$BIN" > "$W/list.out" 2>&1 & CL_PID=$!
WIN=$(win) || fail "no menu window"; xdotool windowfocus "$WIN" 2>/dev/null; sleep 5
click "$WIN" 426 284; sleep 3; shot "$WIN" before
[ "$(colour before 85 85 255)" = 0 ] || bad "negative control: blue description before the server was added"
click "$WIN" 634 396; shot "$WIN" add
click "$WIN" 426 152; erase 20; typed "Gate Server"
click "$WIN" 426 232; typed "127.0.0.1:$PORT"
click "$WIN" 426 356; sleep 5; shot "$WIN" added
[ "$(entry 1)" = "server=127.0.0.1:$PORT${TAB}Gate Server" ] || bad "add: entry not saved on top ($(entry 1))"
[ "$(grep -c '^server=' "$MCPLAY_CONFIG")" = 10 ] || bad "add: the list does not hold ten servers"
[ "$(colour added 85 85 255)" -gt 20 ] && [ "$(colour added 85 255 85)" -gt 20 ] || bad "ping: the coloured description is not drawn"
[ "$(colour added 255 0 255)" -gt 1000 ] || bad "ping: the server icon is not drawn"
click "$WIN" 300 104; click "$WIN" 98 128; shot "$WIN" moved
[ "$(entry 2)" = "server=127.0.0.1:$PORT${TAB}Gate Server" ] || bad "move: the entry did not move down ($(entry 2))"
click "$WIN" 190 444; shot "$WIN" edit
click "$WIN" 426 152; erase 20; typed "Renamed"; click "$WIN" 426 356
[ "$(entry 2)" = "server=127.0.0.1:$PORT${TAB}Renamed" ] || bad "edit: the name did not change in place ($(entry 2))"
click "$WIN" 426 396; typed "127.0.0.1:$PORT"; xdotool key Return
for i in $(seq 1 60); do grep -q 'ListBot joined the game' "$W/server.log" && break; sleep 0.5; done
grep -q 'ListBot joined the game' "$W/server.log" || bad "direct connection: no join"
kill "$CL_PID" 2>/dev/null; wait "$CL_PID" 2>/dev/null

# Open to LAN: our own world, unreachable from the network until the button is pressed
MCPLAY_RUN_S=90 "$BIN" > "$W/lan.out" 2>&1 & CL_PID=$!
WIN=$(win) || fail "no menu window"; xdotool windowfocus "$WIN" 2>/dev/null; sleep 5
click "$WIN" 426 236; sleep 1; click "$WIN" 584 396; click "$WIN" 266 444
for i in $(seq 1 60); do grep -q 'session start' "$W/lan.out" && break; sleep 0.5; done
sleep 12
python3 -I tools/mc/menu/lan_listen.py 4 >/dev/null && bad "negative control: announced before Open to LAN"
xdotool key Escape; sleep 1; shot "$WIN" pause; click "$WIN" 532 300
LAN_PORT=$(python3 -I tools/mc/menu/lan_listen.py 10) || LAN_PORT=""
[ -n "$LAN_PORT" ] || bad "lan: no announcement"
ADDRESS=$(hostname -I | awk '{print $1}')
[ -n "$LAN_PORT" ] && { timeout 5 bash -c "exec 9<>/dev/tcp/$ADDRESS/$LAN_PORT" 2>/dev/null || bad "lan: port $LAN_PORT not reachable on $ADDRESS"; }
kill "$CL_PID" 2>/dev/null; wait "$CL_PID" 2>/dev/null; CL_PID=""

[ $ERR -eq 0 ] && echo "RESULT mc-serverlist: ok" || echo "RESULT mc-serverlist: FAIL"
exit $ERR
