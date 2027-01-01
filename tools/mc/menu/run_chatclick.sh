#!/usr/bin/env bash
# tools/mc/menu/run_chatclick.sh -- clickable chat text against the official 1.20.1 server: hover tooltip, run_command,
# suggest_command; a plain line must do nothing.
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
. tools/mc/menu/gate_env.sh
set -uo pipefail
fail() { echo "  FAIL  $1"; echo "RESULT mc-chatclick: FAIL"; exit 1; }
for t in Xvfb java xdotool xwd python3; do command -v $t >/dev/null || fail "missing tool: $t"; done
BIN=${MCPLAY_BIN:-}
if [ -z "$BIN" ]; then BIN="$W/mcplay"; $FIRNC -o "$BIN" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }; fi
CL_PID=""
trap '[ -n "$CL_PID" ] && kill $CL_PID 2>/dev/null; cleanup' EXIT

mkdir -p "$W/srv" "$W/game"
MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 >/dev/null || fail "server download"
echo "eula=true" > "$W/srv/eula.txt"
PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
printf '%s\n' server-ip=127.0.0.1 server-port="$PORT" online-mode=false level-type=minecraft:flat generate-structures=false view-distance=3 > "$W/srv/server.properties"
mkfifo "$W/cmd"
( cd "$W/srv" && exec "${JAVA:-/usr/bin/java}" -Xmx1G -Xms256M -jar server.jar nogui < "$W/cmd" > "$W/server.log" 2>&1 ) &
SRV_PID=$!
exec 3>"$W/cmd"
for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
grep -q 'Done (' "$W/server.log" || fail "server did not start"

menu_xvfb
export MCPLAY_CONFIG="$W/m.cfg" MCPLAY_GAME_DIR="$W/game" MCPLAY_WORLDGEN="$W/no-worldgen"
printf 'name=ClickBot\nprotocol=763\nview=3\n' > "$MCPLAY_CONFIG"
MCPLAY_RUN_S=90 timeout 170 "$BIN" 127.0.0.1 "$PORT" ClickBot > "$W/chat.out" 2>&1 & CL_PID=$!
WIN=$(win) || fail "no window"; xdotool windowfocus "$WIN" 2>/dev/null
for i in $(seq 1 60); do grep -q 'ClickBot joined the game' "$W/server.log" && break; sleep 0.5; done
grep -q 'ClickBot joined the game' "$W/server.log" || fail "no join"
sleep 8
# a chat line is 9 GUI pixels (18 window pixels); the newest row ends at height - 40 GUI pixels
ROW1=390
printf '%s\n' 'tellraw @a {"text":"PLAINPLAINPLAIN"}' >&3
printf '%s\n' 'tellraw @a {"text":"RUNRUNRUNRUN","color":"aqua","clickEvent":{"action":"run_command","value":"/me ran-by-click"},"hoverEvent":{"action":"show_text","contents":{"text":"tooltip text","color":"gold"}}}' >&3
printf '%s\n' 'tellraw @a {"text":"SUGSUGSUGSUG","color":"yellow","clickEvent":{"action":"suggest_command","value":"/me suggested-by-click"}}' >&3
sleep 2; xdotool key t; sleep 1
click "$WIN" 40 $((ROW1 - 36)) # the plain line
grep -q 'ran-by-click' "$W/server.log" && bad "negative control: clicking plain text ran a command"
xdotool mousemove --window "$WIN" 40 $((ROW1 - 18)); sleep 1; shot "$WIN" hover
click "$WIN" 40 $((ROW1 - 18))
for i in $(seq 1 20); do grep -q 'ran-by-click' "$W/server.log" && break; sleep 0.5; done
grep -q '\* ClickBot ran-by-click' "$W/server.log" || bad "run_command: the server did not get the command"
click "$WIN" 40 $((ROW1 - 18)); sleep 1; shot "$WIN" suggested # the /me answer pushed the lines up by one
xdotool key Return
for i in $(seq 1 20); do grep -q 'suggested-by-click' "$W/server.log" && break; sleep 0.5; done
grep -q '\* ClickBot suggested-by-click' "$W/server.log" || bad "suggest_command: the text did not arrive in the input line"

[ $ERR -eq 0 ] && echo "RESULT mc-chatclick: ok" || echo "RESULT mc-chatclick: FAIL"
exit $ERR
