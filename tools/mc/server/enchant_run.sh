#!/usr/bin/env bash
# tools/mc/server/enchant_run.sh -- what protection enchantments take off a hit, Firn server against vanilla 1.20.1 with the same bot.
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
fail() { echo "  FAIL  $1"; echo "RESULT mc-server-enchant: FAIL"; exit 1; }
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
  printf 'server-ip=127.0.0.1\nserver-port=%s\nonline-mode=false\ngamemode=creative\nview-distance=4\nlevel-type=flat\ngenerate-structures=false\nlevel-name=world\nspawn-protection=0\nenforce-secure-profile=false\ndifficulty=peaceful\n' "$port" > "$W/server.properties"
  if [ "$server" = vanilla ]; then ( cd "$W" && exec "${JAVA:-java}" -Xmx1G -jar "$JAR" --nogui < in > "$out.log" 2>&1 ) &
  else ( cd "$W" && exec ./fmc nogui --protocol 763 --port "$port" < in > "$out.log" 2>&1 ) &
  fi
  SPID=$!
  for _ in $(seq 1 180); do grep -aq 'Done (' "$W/$out.log" 2>/dev/null && break; sleep 1; done
  grep -aq 'Done (' "$W/$out.log" || fail "$server did not start for $out"
  timeout 200 node "$TOOLS/bot_enchant.cjs" 127.0.0.1 "$port" > "$W/$out.json" 2>"$W/$out.err" || fail "bot of $out: $(tail -1 "$W/$out.err")"
  echo stop >&3
  wait $SPID || fail "$server of $out ended with an error"
  SPID=""
}
life vanilla run vanilla
rm -rf "$W/world"
life firn run firn
[ -n "${PERSIST_KEEP:-}" ] && mkdir -p "$PERSIST_KEEP" && cp "$W"/*.json "$W"/*.log "$PERSIST_KEEP"/

python3 -I - "$W" <<'PY' && echo "RESULT mc-server-enchant: ok" || fail "the runs differ"
import json, sys
ref, got = (json.load(open(f"{sys.argv[1]}/{n}.json")) for n in ("vanilla", "firn"))
# Negative control built into the cases: the fitting enchantment must leave more health than none, the wrong kind the same.
assert ref["protection_magic"][1] > ref["plain_magic"][1] == ref["fire_against_magic"][1], f"cases prove nothing: {ref}"
bad = [k for k in ref if got.get(k) != ref[k]]
for k in bad:
    print(f"  FAIL  {k}: vanilla {ref[k]} firn {got.get(k)}")
if not bad:
    print(f"  ok    {len(ref)} observations identical to vanilla")
sys.exit(1 if bad else 0)
PY
