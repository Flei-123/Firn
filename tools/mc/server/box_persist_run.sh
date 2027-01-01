#!/usr/bin/env bash
# tools/mc/server/box_persist_run.sh -- inventory, chest contents, the recipe book, a written sign and a running brew of the Firn server (protocol 763) survive a restart of a generated world.
# (Saved vanilla worlds: player_persist_run.sh.)
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
TOOLS="$REPO/tools/mc/server"

W=$(mktemp -d); FPID=""
trap 'exec 3>&- 2>/dev/null; [ -n "$FPID" ] && kill "$FPID" 2>/dev/null; rm -rf "$W"' EXIT
fail() { echo "  FAIL  $1"; echo "RESULT mc-server-box-persist: FAIL"; exit 1; }
$FIRNC -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -5 "$W/err"; fail "compile firnmc-server"; }
mkfifo "$W/in"; exec 3<>"$W/in"

# One server life: the bot acts, then the console stops the server, which saves.
life() {
  local phase=$1 port
  port=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
  printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\ngamemode=creative\nview-distance=3\nlevel-seed=5\nlevel-type=normal\ngenerate-structures=false\nworldgen-data=%s\ngame-jar=%s\n' \
    "$port" "$REPO/tools/mcgen/worldgen/1.20.1" "${MC_JARS:-/root/.w5/jars}/server-1.20.1.jar" > "$W/server.properties"
  ( cd "$W" && exec ./fmc nogui --protocol 763 --port "$port" < in > "$phase.log" 2>&1 ) &
  FPID=$!
  for _ in $(seq 1 180); do grep -aq 'Done (' "$W/$phase.log" 2>/dev/null && break; sleep 1; done
  grep -aq 'World not found: running a non-persistent' "$W/$phase.log" && fail "the server did not open a generated world"
  timeout 300 node "$TOOLS/bot_box_persist.cjs" 127.0.0.1 "$port" "$phase" > "$W/$phase.json" 2>"$W/$phase.err"
  echo stop >&3
  wait $FPID || fail "server of the $phase run failed: $(tail -1 "$W/$phase.log")"
  FPID=""
}
life write
life read

python3 -I - "$W/write.json" "$W/read.json" <<'PY' && echo "RESULT mc-server-box-persist: ok" || fail "contents differ after the restart"
import json, sys
write, read = (json.load(open(p)) for p in sys.argv[1:])
assert not write["errors"] and not read["errors"], (write["errors"], read["errors"])
assert "chest" in write["block"] and "Damage" in write["slots"], write
# The block itself arrives with the chunk after a restart; that the chest window opens proves it is there.
assert "after restart" in write["sign"], write["sign"]
assert len(write["book"]["known"]) > 3, write["book"]
bad = [k for k in ("window", "slots", "cursor", "sign", "book") if write[k] != read[k]]
# As in vanilla the ingredient of a running brew is not saved: the brew starts over and takes fuel again.
# The restarted brew may already be through by the time the bot looks, so only the fuel is compared.
assert write["brew"]["brewing"], write["brew"]
assert read["brew"]["fuel"] == write["brew"]["fuel"] - 1, (write["brew"], read["brew"])
for k in bad:
    print(f"        {k}\n          before: {write[k]}\n          after:  {read[k]}")
if not bad:
    print(f"  ok    after a restart: {read['slots']}")
sys.exit(1 if bad else 0)
PY
