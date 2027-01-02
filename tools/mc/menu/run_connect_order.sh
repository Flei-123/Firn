#!/usr/bin/env bash
# tools/mc/menu/run_connect_order.sh -- the client loads its resources BEFORE it connects: a server (ours after 15 s, vanilla after
# 30 s) drops a connection that stays silent, and the first start with an empty cache unpacks sounds for many seconds on a phone.
# MCPLAY_BIN=<older client> is the negative control: it must fail.
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
export MC_VANILLA_ASSETS=${MC_VANILLA_ASSETS:-/root/.w5/sound-assets}
. tools/mc/menu/gate_env.sh
set -uo pipefail
MAX_SILENT_MS=3000
fail() { echo "  FAIL  $1"; echo "RESULT mc-connect-order: FAIL"; exit 1; }
BIN=${MCPLAY_BIN:-}
if [ -z "$BIN" ]; then BIN="$W/mcplay"; $FIRNC -o "$BIN" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }; fi
CL_PID=""; LISTEN_PID=""
trap 'for p in $CL_PID $LISTEN_PID; do kill $p 2>/dev/null; done; cleanup' EXIT
menu_xvfb
mkdir -p "$W/home" "$W/game"
export HOME="$W/home" XDG_CACHE_HOME="$W/home/.cache" MCPLAY_GAME_DIR="$W/game" MCPLAY_CONFIG="$W/m.cfg" MCPLAY_AUDIO=1
printf 'name=Solo\nprotocol=763\nview=3\n' > "$MCPLAY_CONFIG"
python3 -I tools/mc/menu/silent_listener.py "$W/port" > "$W/silent" & LISTEN_PID=$!
for _ in $(seq 1 50); do [ -s "$W/port" ] && break; sleep 0.1; done
MCPLAY_RUN_S=60 "$BIN" 127.0.0.1 "$(cat "$W/port")" Solo > "$W/client.out" 2>&1 & CL_PID=$!
wait "$LISTEN_PID"; LISTEN_PID=""
SILENT=$(cat "$W/silent")
[ -n "$SILENT" ] && [ "$SILENT" != none ] || fail "the client sent nothing"
find "$W/home" -name 'vanillasnd-*.zip' | grep . >/dev/null || { grep -E "vanilla|sounds" "$W/client.out"; find "$W/home" | head; fail "the cache was not built, the gate measured nothing"; }
echo "  silent for $SILENT ms after connecting"
[ "$SILENT" -le "$MAX_SILENT_MS" ] || fail "connected $SILENT ms before the first packet (at most $MAX_SILENT_MS)"
echo "RESULT mc-connect-order: ok"
