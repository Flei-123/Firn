#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/mc/play/run_firn_trade.sh -- mcplay (1.20.1, Xvfb) trades with a villager of firnmc-server through the merchant window: a
#   mason is hired at a stonecutter, the first offer is clicked and its result shift-taken; what the server drops on death must show the trade.
#   Prints `RESULT mc-play-firn-trade: ok|FAIL`. Env: FIRNC, MC_KEEP=<dir> keeps the logs.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/testkit/firnc.sh
export FIRNLIB="$(pwd)/lib"
NM=Trader
START=64
W=$(mktemp -d); SRV_PID=""; XV_PID=""; PP=""
cleanup() {
    exec 3>&- 2>/dev/null
    for p in $PP $XV_PID $SRV_PID; do kill "$p" 2>/dev/null; done
    sleep 1
    [ -n "$SRV_PID" ] && kill -9 "$SRV_PID" 2>/dev/null
    [ -n "${MC_KEEP:-}" ] && mkdir -p "$MC_KEEP" && cp "$W"/*.log "$W"/*.out "$MC_KEEP"/ 2>/dev/null
    rm -rf "$W"
}
trap cleanup EXIT
fail() { echo "  FAIL  $1"; echo "RESULT mc-play-firn-trade: FAIL"; exit 1; }
for t in Xvfb xdotool python3 node; do command -v $t >/dev/null || fail "missing tool: $t"; done

$FIRNC --opt-level=dev-fast -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
$FIRNC --opt-level=dev-fast -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "firnmc-server does not compile"; }
MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars} bash tools/mcclient/fetch_client.sh "$W/cj" 1.20.1 >/dev/null 2>&1 || fail "no 1.20.1 client jar"

mkdir -p "$W/srv"
PORT=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
mkfifo "$W/in"; exec 3<>"$W/in"
( cd "$W/srv" && exec "$W/fmc" nogui --protocol 763 --port "$PORT" < "$W/in" > "$W/server.log" 2>&1 ) &
SRV_PID=$!
wait_line() { for _ in $(seq 1 "$3"); do grep -q "$1" "$2" 2>/dev/null && return 0; sleep 1; done; return 1; }
wait_line 'Done (' "$W/server.log" 60 || { tail -10 "$W/server.log"; fail "server did not start"; }

DN=$(bash tools/mc/pick_display.sh 90 100)
Xvfb :$DN -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
bash tools/mc/wait_display.sh $DN
export DISPLAY=:$DN
env MC_VANILLA=1 MC_VANILLA_JAR="$W/cj/client.jar" MC_VANILLA_ASSETS="${MC_VANILLA_ASSETS:-/root/.w5/menu-assets}" MC_VANILLA_INDEX=5 \
    MCPLAY_AUDIO=0 MCPLAY_CREATIVE=0 MCPLAY_CONT_UI=6 MCPLAY_PROGRESS=1 MCPLAY_CONT_LOG=1 MCPLAY_RUN_S=130 MCPLAY_VIEW=3 MCPLAY_FPS=30 \
    MCPLAY_W=640 MCPLAY_H=360 timeout 240 "$W/mcplay" 127.0.0.1 "$PORT" "$NM" > "$W/client.out" 2>&1 &
PP=$!
wait_line "$NM joined the game" "$W/server.log" 90 || fail "client did not join"
wait_line 'mcplay: progress .* chunks=[1-9][0-9]' "$W/client.out" 60 || fail "client got no chunks"
sleep 3

echo "op Helper" >&3
sleep 1
node tools/mc/play/firn_trade_setup.cjs 127.0.0.1 "$PORT" "$NM" "$START" 2>"$W/setup.log" || fail "setup bot: $(head -3 "$W/setup.log")"

wait_line 'contui cell trade0 ' "$W/client.out" 30 || fail "villager window did not open: $(grep 'contui FAIL' "$W/client.out" | head -1)"
grep -q 'contui open kind=8 ' "$W/client.out" || fail "wrong window: $(grep 'contui open' "$W/client.out" | head -1)"
wait_line 'mcplay: trades ' "$W/client.out" 5 || fail "no offers received"
sleep 1
cell() { grep "contui cell $1 " "$W/client.out" | head -1 | sed -n 's/.* x=\([0-9]*\) y=\([0-9]*\).*/\1 \2/p'; }
click() { xdotool mousemove $(cell "$1"); sleep 0.5; xdotool mousedown 1; sleep 0.25; xdotool mouseup 1; sleep 1.5; }
click trade0
xdotool keydown shift; sleep 0.2; click ws=2; xdotool keyup shift; sleep 1
xdotool key Escape
sleep 1
grep -h 'mcplay: trades \|mcplay: trade click' "$W/client.out" | head -2 | sed 's/^/  /'
node tools/mc/play/firn_trade_check.cjs 127.0.0.1 "$PORT" "$NM" "$START" || fail "the server's inventory does not show one trade"
echo "RESULT mc-play-firn-trade: ok"
