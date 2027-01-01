# shellcheck shell=bash
# tools/mc/server/vehicle_env.sh -- runs $BOT against vanilla and Firn on a flat world and compares its fact lines
# (at least $EXPECT of them). Sourced by boat_run.sh and the other vehicle gates, from the repository root.
. tools/testkit/firnc.sh
export FIRNLIB="$PWD/lib"
JARS=${MC_JARS:-/root/.w5/jars}
JAVA=${JAVA:-/root/tools/jdk25/bin/java}
W=$(mktemp -d)
VPID=""; FPID=""
cleanup() { exec 3>&- 2>/dev/null; for p in $VPID $FPID; do kill "$p" 2>/dev/null; done; sleep 1; for p in $VPID $FPID; do kill -9 "$p" 2>/dev/null; done; rm -rf "$W"; }
trap cleanup EXIT
free_port() { python3 -I -c 'import socket;s=socket.socket();s.bind(("127.0.0.1",0));print(s.getsockname()[1])'; }
VPORT=$(free_port); FPORT=$(free_port)
$FIRNC -o "$W/mcsrv" demos/mcsrv/main.fi 2>"$W/err" || { echo "  FAIL  compile mcsrv"; head -5 "$W/err"; exit 1; }
mkdir -p "$W/vanilla"
printf '%s\n' online-mode=false "server-port=$VPORT" level-type=flat view-distance=6 simulation-distance=4 spawn-protection=0 \
    enforce-secure-profile=false difficulty=easy generate-structures=false gamemode=creative >"$W/vanilla/server.properties"
echo "eula=true" >"$W/vanilla/eula.txt"
printf '[{"uuid":"%s","name":"%s","level":4}]' "$(python3 -I -c 'import hashlib,uuid;h=bytearray(hashlib.md5(b"OfflinePlayer:Boater").digest());h[6]=h[6]&15|48;h[8]=h[8]&63|128;print(uuid.UUID(bytes=bytes(h)))')" Boater >"$W/vanilla/ops.json"
mkfifo "$W/vanilla/in"; exec 3<>"$W/vanilla/in"
( cd "$W/vanilla" && exec "$JAVA" -Xmx1G -jar "$JARS/server-1.20.1.jar" --nogui <"$W/vanilla/in" >server.out 2>&1 ) &
VPID=$!
"$W/mcsrv" --port "$FPORT" --mode 1 --spawning 2 >"$W/f.out" 2>&1 &
FPID=$!
for _ in $(seq 1 1200); do grep -q 'Done (' "$W/vanilla/server.out" 2>/dev/null && break; sleep 0.1; done
for _ in $(seq 1 600); do grep -q 'listening on' "$W/f.out" 2>/dev/null && break; sleep 0.1; done
grep -q 'Done (' "$W/vanilla/server.out" || { echo "  FAIL  vanilla did not start"; exit 1; }
grep -q 'listening on' "$W/f.out" || { echo "  FAIL  firn did not start"; cat "$W/f.out"; exit 1; }
ERR=0
timeout 200 node "tools/mc/server/$BOT" 127.0.0.1 "$VPORT" >"$W/vanilla.txt" 2>"$W/vbot.err" || { echo "  FAIL  vanilla bot"; tail -5 "$W/vbot.err"; ERR=1; }
timeout 200 node "tools/mc/server/$BOT" 127.0.0.1 "$FPORT" >"$W/firn.txt" 2>"$W/fbot.err" || { echo "  FAIL  firn bot"; tail -5 "$W/fbot.err"; ERR=1; }
echo "vanilla:"; cat "$W/vanilla.txt"
if [ "$(wc -l <"$W/vanilla.txt")" -lt "$EXPECT" ]; then echo "  FAIL  vanilla printed fewer than $EXPECT facts"; ERR=1; fi
if diff "$W/vanilla.txt" "$W/firn.txt" >"$W/diff"; then echo "  ok    firn matches vanilla"; else echo "  FAIL  firn differs (< vanilla, > firn):"; cat "$W/diff"; ERR=1; fi
sed '1s/$/ edited=yes/' "$W/vanilla.txt" >"$W/neg.txt"
if diff "$W/neg.txt" "$W/firn.txt" >/dev/null; then echo "  FAIL  negative control not detected"; ERR=1; else echo "  ok    negative control detected"; fi
echo stop >&3
wait "$VPID" 2>/dev/null
[ -n "${GATE_KEEP:-}" ] && mkdir -p "$GATE_KEEP" && cp "$W"/*.txt "$W"/*.err "$W"/f.out "$GATE_KEEP"/ && cp "$W/vanilla/server.out" "$GATE_KEEP"/
exit $ERR
