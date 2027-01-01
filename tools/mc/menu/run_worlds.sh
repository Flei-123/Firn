#!/usr/bin/env bash
# tools/mc/menu/run_worlds.sh -- singleplayer menus: empty list -> create a world (name, cheats, seed, game rule) -> play it on the
# integrated server -> /setblock is saved -> rename, backup, delete (cancel first) -> the official 1.20.1 server loads the world we made.
# Needs MC_VANILLA_JAR (+ assets), java, Xvfb, xdotool, xwd, python3 + Pillow. Run via heavy. Prints `RESULT mc-worlds: ok`.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/testkit/firnc.sh
. tools/mc/menu/gate_env.sh
fail() { echo "  FAIL  $1"; echo "RESULT mc-worlds: FAIL"; exit 1; }
for t in Xvfb java xdotool xwd python3; do command -v $t >/dev/null || fail "missing tool: $t"; done
[ -f "$MC_VANILLA_JAR" ] || fail "missing $MC_VANILLA_JAR"
$FIRNC -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
menu_xvfb
export MCPLAY_GAME_DIR="$W/game" MCPLAY_WORLDGEN="$W/no-worldgen"
printf 'name=Solo\nprotocol=763\nview=4\n' > "$W/m.cfg"
export MCPLAY_CONFIG="$W/m.cfg"
SAVE="$W/game/saves/GateWorld"

start() { MCPLAY_RUN_S=$1 "$W/mcplay" > "$W/$2.out" 2>&1 & PID=$!; WIN=$(win) || fail "$2: no menu window"; xdotool windowfocus "$WIN" 2>/dev/null; xdotool mousemove --window "$WIN" 5 5; sleep 2; }
singleplayer() { click "$WIN" 426 236; sleep 1; }

start 90 create
singleplayer; shot "$WIN" list_empty
click "$WIN" 584 396
click "$WIN" 426 90; erase 9; typed "GateWorld"
click "$WIN" 266 192
click "$WIN" 426 264; typed "12345"
shot "$WIN" create
click "$WIN" 426 320; shot "$WIN" rules
click "$WIN" 216 80
click "$WIN" 426 444
click "$WIN" 266 444
for i in $(seq 1 60); do grep -q 'session start' "$W/create.out" && break; sleep 0.5; done
sleep 12; shot "$WIN" world
xdotool key t; sleep 1; typed "/setblock 8 -60 12 minecraft:diamond_block"; xdotool key Return; sleep 3
shot "$WIN" setblock
wait $PID; [ $? -eq 0 ] || bad "create: exit code $(tail -3 "$W/create.out")"
for f in level.dat firn_world.txt firn_rules.nbt icon.png; do [ -s "$SAVE/$f" ] || bad "create: $f missing"; done
grep -q '^12345$' "$SAVE/firn_world.txt" 2>/dev/null || bad "create: seed not stored"
[ -s "$SAVE/firn_edits.bin" ] || bad "play: the placed block was not saved"

start 60 manage
singleplayer; shot "$WIN" list_one
click "$WIN" 190 444; click "$WIN" 426 110; erase 9; typed "Renamed"
click "$WIN" 426 180; shot "$WIN" edit
ls "$W/game/backups" 2>/dev/null | grep -c '_GateWorld$' >/dev/null || bad "edit: no backup folder"
click "$WIN" 324 276; shot "$WIN" list_renamed
python3 -I -c 'import sys,gzip; sys.exit(0 if b"Renamed" in gzip.open(sys.argv[1]).read() else 1)' "$SAVE/level.dat" || bad "edit: LevelName not changed"
cp -r "$SAVE" "$W/vanilla_copy"
click "$WIN" 346 444; shot "$WIN" delete
click "$WIN" 584 280
[ -s "$SAVE/level.dat" ] || bad "delete: Cancel removed the world"
click "$WIN" 346 444; click "$WIN" 268 280; sleep 1
[ -e "$SAVE" ] && bad "delete: the world folder is still there"
shot "$WIN" list_deleted
kill "$PID" 2>/dev/null; wait "$PID" 2>/dev/null

# The world as we wrote it, opened by the official server.
mkdir -p "$W/srv"
MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$W/srv" 1.20.1 || fail "server download"
echo "eula=true" > "$W/srv/eula.txt"
PORT=$(python3 -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\nlevel-name=world\nview-distance=3\n' "$PORT" > "$W/srv/server.properties"
cp -r "$W/vanilla_copy" "$W/srv/world"
rm -f "$W/srv/world/firn_world.txt" "$W/srv/world/firn_rules.nbt" "$W/srv/world/firn_edits.bin"
mkfifo "$W/in"; exec 3<>"$W/in"
( cd "$W/srv" && exec "${JAVA:-/usr/bin/java}" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) &
SRV_PID=$!
for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
grep -q 'Done (' "$W/server.log" || { tail -15 "$W/server.log"; fail "vanilla does not load the created world"; }
printf 'seed\ngamerule keepInventory\nstop\n' >&3
for i in $(seq 1 60); do kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
SRV_PID=""
says() { grep -qE "$1" "$W/server.log"; }
says 'Seed: \[12345\]' || bad "vanilla: seed differs"
says 'keepInventory is currently set to: true' || bad "vanilla: the toggled game rule is not set"
says 'Seed: \[54321\]' && bad "negative control: a wrong seed matched"
[ $ERR -eq 0 ] && echo "RESULT mc-worlds: ok" || echo "RESULT mc-worlds: FAIL"
exit $ERR
