#!/usr/bin/env bash
# tools/mc/menu/run_options.sh -- option pages end to end: clicked in the title menu and the pause menu, saved, and seen by the
# official 1.20.1 server (skin parts and main hand through a second player, chat visibility through the server's answer).
# OPT_NEG=1 leaves out the in game click on "Jacket"; the gate then has to FAIL at "the server did not get the changed skin".
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
. tools/mc/menu/gate_env.sh
set -uo pipefail
fail() { echo "  FAIL  $1"; echo "RESULT mc-options: FAIL"; exit 1; }
for t in Xvfb java node xdotool xwd python3; do command -v $t >/dev/null || fail "missing tool: $t"; done
export NODE_PATH="${NODE_PATH:-/root/firn/tools/mcserver/node_modules}"
BIN=${MCPLAY_BIN:-}
if [ -z "$BIN" ]; then BIN="$W/mcplay"; $FIRNC -o "$BIN" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }; fi
CL_PID=""; BOT_PID=""
trap 'for p in $CL_PID $BOT_PID; do kill $p 2>/dev/null; done; cleanup' EXIT

mkdir -p "$W/srv"
MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 >/dev/null || fail "server download"
echo "eula=true" > "$W/srv/eula.txt"
PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
printf '%s\n' server-ip=127.0.0.1 server-port="$PORT" online-mode=false level-type=minecraft:flat generate-structures=false view-distance=3 simulation-distance=3 \
    difficulty=peaceful spawn-monsters=false enforce-secure-profile=false > "$W/srv/server.properties"
mkfifo "$W/in"; exec 3<>"$W/in"
( cd "$W/srv" && exec "${JAVA:-/usr/bin/java}" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) &
SRV_PID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
grep -q 'Done (' "$W/server.log" || fail "server did not start"

menu_xvfb
export MCPLAY_CONFIG="$W/m.cfg" XDG_CONFIG_HOME="$W/xdg"
printf 'name=Solo\nprotocol=763\nview=3\n' > "$MCPLAY_CONFIG"
saved() { grep -qx "$1" "$W/options.txt"; }
# grid cells of an options page at 854x480: two columns, seven rows
L=266; R=586; ROW0=76; ROW1=124; ROW3=220; DONE_X=427; DONE_Y=436

# 1. title menu: change, leave, check the file
MCPLAY_RUN_S=60 "$BIN" > "$W/menu.out" 2>&1 & CL_PID=$!
WIN=$(win) || fail "no menu window"; xdotool windowfocus "$WIN" 2>/dev/null; sleep 6; shot "$WIN" title
click "$WIN" ${TITLE_OPTIONS_X:-326} ${TITLE_OPTIONS_Y:-404}; shot "$WIN" options
click "$WIN" $L $ROW1; shot "$WIN" skin
click "$WIN" $L $ROW0; click "$WIN" $L $ROW3; click "$WIN" $R $ROW3; shot "$WIN" skin_changed
click "$WIN" $DONE_X $DONE_Y
for page in "sounds $R $ROW1" "video $L 172" "controls $R 172" "language $L $ROW3" "chat $R $ROW3" "access $R 268"; do
    set -- $page; click "$WIN" $2 $3; shot "$WIN" page_$1; xdotool key Escape; sleep 0.6
done
kill $CL_PID 2>/dev/null; wait $CL_PID 2>/dev/null; CL_PID=""
saved modelPart_cape:false || bad "menu: cape setting not saved"
saved modelPart_hat:false || bad "menu: hat setting not saved"
saved 'mainHand:"left"' || bad "menu: main hand not saved"
saved modelPart_jacket:true || bad "menu: an untouched option changed"

# the chosen language translates the menu: the Singleplayer button reads differently in de_de
INDEX_FILE="$MC_VANILLA_ASSETS/indexes/$MC_VANILLA_INDEX.json"
HASH=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["objects"]["minecraft/lang/de_de.json"]["hash"])' "$INDEX_FILE")
cp -r "$MC_VANILLA_ASSETS" "$W/assets"; mkdir -p "$W/assets/objects/${HASH:0:2}"
curl -sfo "$W/assets/objects/${HASH:0:2}/$HASH" "https://resources.download.minecraft.net/${HASH:0:2}/$HASH" || fail "cannot fetch de_de.json"
mkdir -p "$W/de"; cp "$MCPLAY_CONFIG" "$W/de/m.cfg"; sed 's/^lang:.*/lang:de_de/' "$W/options.txt" > "$W/de/options.txt"
MC_VANILLA_ASSETS="$W/assets" MCPLAY_CONFIG="$W/de/m.cfg" MCPLAY_RUN_S=30 "$BIN" > "$W/menu_de.out" 2>&1 & CL_PID=$!
WIN=$(win) || fail "no menu window"; sleep 6; shot "$WIN" title_de
kill $CL_PID 2>/dev/null; wait $CL_PID 2>/dev/null; CL_PID=""
python3 -I -c 'import sys; from PIL import Image, ImageChops
a, b = (Image.open(p).convert("RGB").crop((230, 220, 624, 252)) for p in sys.argv[1:])
sys.exit(0 if ImageChops.difference(a, b).getbbox() else 1)' "$W/title.png" "$W/title_de.png" || bad "language: the title screen did not change"

# 2. a session starts with the saved values, then changes them in the pause menu
node tools/mc/menu/skin_observer.cjs "$PORT" > "$W/bot.out" 2>&1 & BOT_PID=$!
for i in $(seq 1 60); do grep -q 'Observer joined the game' "$W/server.log" && break; sleep 0.5; done
grep -q 'Observer joined the game' "$W/server.log" || fail "observer did not join"
MCPLAY_RUN_S=150 MCPLAY_CREATIVE=0 MCPLAY_VIEW=3 "$BIN" 127.0.0.1 "$PORT" Solo > "$W/client.out" 2>&1 & CL_PID=$!
for i in $(seq 1 120); do grep -q 'Solo joined the game' "$W/server.log" && break; sleep 0.5; done
grep -q 'Solo joined the game' "$W/server.log" || fail "client did not join"
sleep 8; WIN=$(win) || fail "no client window"; xdotool windowfocus "$WIN" 2>/dev/null
last_seen() { grep '^seen ' "$W/bot.out" | tail -1; }
[ "$(last_seen)" = 'seen parts=62 hand=0' ] || bad "join: the server did not get the saved skin ($(last_seen))"
say_chat() { xdotool key t; sleep 1; typed "$1"; xdotool key Return; sleep 2; }
say_chat hello-before
grep -q '<Solo> hello-before' "$W/server.log" || bad "chat: no message before the change"

xdotool key Escape; sleep 1; click "$WIN" 320 300; click "$WIN" $L $ROW1
[ "${OPT_NEG:-0}" = 1 ] || click "$WIN" $R $ROW0
shot "$WIN" pause_skin; sleep 1
[ "$(last_seen)" = 'seen parts=60 hand=0' ] || bad "pause: the server did not get the changed skin ($(last_seen))"
xdotool key Escape; sleep 0.6
click "$WIN" $R $ROW3; click "$WIN" $L $ROW0; click "$WIN" $L $ROW0; shot "$WIN" pause_chat
xdotool key Escape; sleep 0.6; xdotool key Escape; sleep 0.6; xdotool key Escape; sleep 1
say_chat hello-hidden
shot "$WIN" chat_hidden
grep -q '<Solo> hello-hidden' "$W/server.log" && bad "chat: the server still accepted chat although it is hidden"
saved chatVisibility:2 || bad "chat: visibility not saved"

[ $ERR -eq 0 ] && echo "RESULT mc-options: ok" || echo "RESULT mc-options: FAIL"
exit $ERR
