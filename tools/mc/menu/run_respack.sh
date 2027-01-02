#!/usr/bin/env bash
# tools/mc/menu/run_respack.sh -- resource packs against the official 1.20.1 server: the offered pack is asked for, downloaded,
# hash checked and drawn; declining a required pack disconnects; a wrong hash is reported and not applied; a pack chosen on the
# resource pack page is drawn. The test pack turns gold blocks magenta.
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
. tools/mc/menu/gate_env.sh
set -uo pipefail
fail() { echo "  FAIL  $1"; echo "RESULT mc-respack: FAIL"; exit 1; }
for t in Xvfb java xdotool xwd python3 sha1sum; do command -v $t >/dev/null || fail "missing tool: $t"; done
BIN=${MCPLAY_BIN:-}
if [ -z "$BIN" ]; then BIN="$W/mcplay"; $FIRNC -o "$BIN" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }; fi
CL_PID=""; HTTP_PID=""
trap 'for p in $CL_PID $HTTP_PID; do kill $p 2>/dev/null; done; cleanup' EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }

mkdir -p "$W/web" "$W/game/resourcepacks"
python3 -I tools/mc/menu/make_test_pack.py "$W/web/pack.zip"
SHA=$(sha1sum "$W/web/pack.zip" | cut -c1-40)
HTTP_PORT=$(free_port)
python3 -I -m http.server "$HTTP_PORT" --bind 127.0.0.1 --directory "$W/web" > "$W/http.log" 2>&1 & HTTP_PID=$!

stop_server() { [ -n "$SRV_PID" ] || return 0; echo stop >&3; wait "$SRV_PID" 2>/dev/null; SRV_PID=""; exec 3>&-; }
# start_server NAME [extra property lines...]
start_server() {
    local name=$1; shift
    local dir="$W/$name"; mkdir -p "$dir"
    MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_server.sh "$dir" 1.20.1 >/dev/null || fail "server download"
    echo "eula=true" > "$dir/eula.txt"
    PORT=$(free_port)
    printf '%s\n' server-ip=127.0.0.1 server-port="$PORT" online-mode=false level-type=minecraft:flat generate-structures=false view-distance=3 \
        simulation-distance=3 gamemode=creative spawn-protection=0 difficulty=peaceful spawn-monsters=false "$@" > "$dir/server.properties"
    rm -f "$W/in"; mkfifo "$W/in"; exec 3<>"$W/in"
    ( cd "$dir" && exec "${JAVA:-/usr/bin/java}" -Xmx1G -Xms256M -jar server.jar nogui < "$W/in" > "$W/server.log" 2>&1 ) &
    SRV_PID=$!
    for i in $(seq 1 180); do grep -q 'Done (' "$W/server.log" 2>/dev/null && break; kill -0 "$SRV_PID" 2>/dev/null || break; sleep 1; done
    grep -q 'Done (' "$W/server.log" || fail "server did not start"
}
wait_line() { local i; for i in $(seq 1 120); do grep -q "$2" "$1" 2>/dev/null && return 0; sleep 0.5; done; return 1; }
# join NAME: a client that looks straight down at a gold floor
join() {
    MCPLAY_RUN_S=200 MCPLAY_VIEW=3 "$BIN" 127.0.0.1 "$PORT" Solo > "$W/$1.out" 2>&1 & CL_PID=$!
    wait_line "$W/server.log" 'Solo joined the game' || fail "$1: client did not join"
    sleep 6; WIN=$(win) || fail "$1: no window"; xdotool windowfocus "$WIN" 2>/dev/null
}
leave() { kill "$CL_PID" 2>/dev/null; wait "$CL_PID" 2>/dev/null; CL_PID=""; }
gold_floor() { echo "execute at Solo run fill ~-6 ~-1 ~-6 ~6 ~-1 ~6 minecraft:gold_block" >&3; echo "execute at Solo run tp Solo ~ ~ ~ 0 90" >&3; sleep 4; }
# magenta NAME: how many pixels of the screenshot are magenta
magenta() {
    shot "$WIN" "$1"
    python3 -I -c 'import sys; from PIL import Image
print(sum(1 for r, g, b in Image.open(sys.argv[1]).convert("RGB").getdata() if r > 120 and b > 120 and g < 80))' "$W/$1.png"
}
# drawn NAME WHAT: waits for the picture, a loaded machine needs longer than any fixed pause
drawn() {
    local n=0
    for _ in $(seq 1 30); do n=$(magenta "$1"); [ "$n" -gt 20000 ] && return 0; sleep 2; done
    bad "$2 ($n magenta pixels)"
}

menu_xvfb
export MCPLAY_GAME_DIR="$W/game" MCPLAY_CONFIG="$W/m.cfg"
printf 'name=Solo\nprotocol=763\nview=3\n' > "$MCPLAY_CONFIG"
OFFER=("resource-pack=http\\://127.0.0.1\\:$HTTP_PORT/pack.zip" "require-resource-pack=true")

# 1. offered, accepted: downloaded and drawn
start_server offered "${OFFER[@]}" "resource-pack-sha1=$SHA"
join accept; shot "$WIN" prompt
click "$WIN" 266 260
wait_line "$W/accept.out" 'server resource pack result=0' || bad "accept: the pack was not reported as loaded"
gold_floor; drawn accepted "accept: the pack texture is not drawn"
grep -q '/pack.zip' "$W/http.log" || bad "accept: nothing was downloaded"
leave; sleep 2

# 2. the required pack refused: we disconnect
BEFORE=$(grep -c 'Solo left the game' "$W/server.log")
MCPLAY_SERVER_PACKS=disabled MCPLAY_RUN_S=60 MCPLAY_VIEW=3 "$BIN" 127.0.0.1 "$PORT" Solo > "$W/decline.out" 2>&1 & CL_PID=$!
wait_line "$W/decline.out" 'server resource pack result=1' || bad "decline: not reported as declined"
for i in $(seq 1 40); do [ "$(grep -c 'Solo left the game' "$W/server.log")" -gt "$BEFORE" ] && break; sleep 0.5; done
[ "$(grep -c 'Solo left the game' "$W/server.log")" -gt "$BEFORE" ] || bad "decline: still connected"
leave; stop_server

# 3. negative control: a wrong hash is refused and nothing changes
rm -rf "$W/game/server-resource-packs"
start_server wrong_hash "resource-pack=http\\://127.0.0.1\\:$HTTP_PORT/pack.zip" "resource-pack-sha1=0000000000000000000000000000000000000000"
export MCPLAY_SERVER_PACKS=enabled
join wrong; wait_line "$W/wrong.out" 'server resource pack result=2' || bad "wrong hash: not reported as failed"
gold_floor; N=$(magenta wrong_hash); [ "$N" -lt 100 ] || bad "wrong hash: the pack was applied anyway ($N magenta pixels)"
leave; stop_server
unset MCPLAY_SERVER_PACKS

# 4. chosen on the resource pack page
cp "$W/web/pack.zip" "$W/game/resourcepacks/gate.zip"
MCPLAY_RUN_S=60 "$BIN" > "$W/menu.out" 2>&1 & CL_PID=$!
WIN=$(win) || fail "no menu window"; xdotool windowfocus "$WIN" 2>/dev/null; sleep 6
click "$WIN" 326 404; click "$WIN" 266 268; shot "$WIN" packs_available
click "$WIN" 266 108; shot "$WIN" packs_selected
click "$WIN" 426 442; sleep 1; leave
grep -qx gate.zip "$W/game/resourcepacks.txt" 2>/dev/null || bad "page: the selection was not saved"
start_server plain
join chosen; gold_floor; drawn chosen "page: the chosen pack is not drawn"
leave

[ $ERR -eq 0 ] && echo "RESULT mc-respack: ok" || echo "RESULT mc-respack: FAIL"
exit $ERR
