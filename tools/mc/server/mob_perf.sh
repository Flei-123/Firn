#!/usr/bin/env bash
# tools/mc/server/mob_perf.sh [mobs] -- average tick time of the server (last ticks of the run) with that many mobs crowded around one player.
set -uo pipefail
cd "$(dirname "$0")/../../.."
FIRNC=${FIRNC:-$(bash tools/mc/firnc.sh)}
export FIRNLIB="$PWD/lib"
MOBS=${1:-200}
W=$(mktemp -d)
FPID=""
trap '[ -n "$FPID" ] && kill "$FPID" 2>/dev/null; rm -rf "$W"' EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
PORT=$(free_port)
$FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
"$W/mcsrv" --port "$PORT" --mode 1 --ticks 1100 > "$W/f.out" 2>&1 &
FPID=$!
sleep 1
node tools/mc/server/bot_mob_perf.cjs 127.0.0.1 "$PORT" "$MOBS" 45
wait $FPID
FPID=""
grep 'stopped' "$W/f.out"
