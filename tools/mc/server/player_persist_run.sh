#!/usr/bin/env bash
# tools/mc/server/player_persist_run.sh -- a world saved by vanilla 1.20.1 (player data, experience, game rules) is read by the Firn
# server, saved again by it, and still reads the same in Firn and in vanilla.
# Env: PERSIST_SRV=<built firnmc-server>  PERSIST_KEEP=<dir>
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
TOOLS="$REPO/tools/mc/server"
JAR=${MC_JARS:-/root/.w5/jars}/server-1.20.1.jar

W=$(mktemp -d); SPID=""
trap 'exec 3>&- 2>/dev/null; [ -n "$SPID" ] && kill "$SPID" 2>/dev/null; rm -rf "$W"' EXIT
fail() { echo "  FAIL  $1"; echo "RESULT mc-server-player-persist: FAIL"; exit 1; }
if [ -n "${PERSIST_SRV:-}" ]; then cp "$PERSIST_SRV" "$W/fmc"
else $FIRNC -o "$W/fmc" demos/firnmc-server/main.fi 2>"$W/err" || { head -5 "$W/err"; fail "compile firnmc-server"; }; fi
mkfifo "$W/in"; exec 3<>"$W/in"
python3 -I -c 'import hashlib,uuid,json
b=bytearray(hashlib.md5(b"OfflinePlayer:KeepBot").digest());b[6]=(b[6]&15)|0x30;b[8]=(b[8]&0x3f)|0x80
print(json.dumps([{"uuid":str(uuid.UUID(bytes=bytes(b))),"name":"KeepBot","level":4,"bypassesPlayerLimit":False}]))' > "$W/ops.json"
echo "eula=true" > "$W/eula.txt"

# One server life on the same world: start, let the bot act, stop from the console (which saves).
life() {
  local server=$1 phase=$2 out=$3 port
  port=$(python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])')
  printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\ngamemode=creative\nforce-gamemode=true\nview-distance=4\nlevel-type=flat\ngenerate-structures=false\nlevel-name=world\nspawn-protection=0\nenforce-secure-profile=false\ndifficulty=peaceful\n' "$port" > "$W/server.properties"
  if [ "$server" = vanilla ]; then ( cd "$W" && exec "${JAVA:-java}" -Xmx1G -jar "$JAR" --nogui < in > "$out.log" 2>&1 ) &
  else ( cd "$W" && exec ./fmc nogui --protocol 763 --port "$port" < in > "$out.log" 2>&1 ) &
  fi
  SPID=$!
  for _ in $(seq 1 180); do grep -aq 'Done (' "$W/$out.log" 2>/dev/null && break; sleep 1; done
  grep -aq 'Done (' "$W/$out.log" || fail "$server did not start for $out"
  timeout 200 node "$TOOLS/bot_player_persist.cjs" 127.0.0.1 "$port" "$phase" > "$W/$out.json" 2>"$W/$out.err" || fail "bot of $out: $(tail -1 "$W/$out.err")"
  echo stop >&3
  wait $SPID || fail "$server of $out ended with an error"
  SPID=""
}
life vanilla write write
life vanilla read vanilla
life firn read firn
life firn read firn_again
life vanilla read vanilla_after
# Negative control: without the player file the join has to look different.
rm -rf "$W/world/playerdata"
life firn read without_file
[ -n "${PERSIST_KEEP:-}" ] && mkdir -p "$PERSIST_KEEP" && cp "$W"/*.json "$W"/*.log "$PERSIST_KEEP"/

python3 -I - "$W" <<'PY' && echo "RESULT mc-server-player-persist: ok" || fail "the runs differ"
import json, sys
runs = {n: json.load(open(f"{sys.argv[1]}/{n}.json")) for n in ("vanilla", "firn", "firn_again", "vanilla_after")}
ref = runs.pop("vanilla")
fresh = json.load(open(f"{sys.argv[1]}/without_file.json"))
assert fresh["experience"] != ref["experience"] and fresh["slots"] != ref["slots"], f"negative control not detected: {fresh}"
print("  ok    negative control: a join without the player file differs")
assert "Damage" in ref["slots"] and ref["experience"][0] == 7 and "7" in ref["randomTickSpeed"], ref
bad = 0
for name, run in runs.items():
    for key, want in ref.items():
        if run.get(key) != want:
            bad += 1
            print(f"  FAIL  {name} {key}\n          vanilla: {want}\n          got:     {run.get(key)}")
    if not bad:
        print(f"  ok    {name}: {len(ref)} observations as vanilla wrote them")
sys.exit(1 if bad else 0)
PY
