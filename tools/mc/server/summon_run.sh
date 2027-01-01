#!/usr/bin/env bash
# tools/mc/server/summon_run.sh -- /summon with NBT behaves like vanilla 1.20.1 (TNT fuse, motion, refused syntax); the same bot
# runs on both servers and the fact lines must be equal; a fused "plain" TNT must make them differ.
# Env: FIRNC, PERF_SRV (ready mcsrv), MC_JARS, JAVA.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/server/perf_env.sh
JARS=${MC_JARS:-/root/.w5/jars}
JAVA=${JAVA:-/root/tools/jdk25/bin/java}

W=$(mktemp -d)
FPID=""; VPID=""
cleanup() {
    exec 3>&- 2>/dev/null
    for p in $FPID $VPID; do kill "$p" 2>/dev/null; done
    sleep 2
    for p in $FPID $VPID; do kill -9 "$p" 2>/dev/null; done
    rm -rf "$W"
}
trap cleanup EXIT

build_server "$W/mcsrv"
PORT=$(free_port)
"$W/mcsrv" --port "$PORT" --mode 1 --view 4 --spawning 2 >"$W/firn.out" 2>&1 &
FPID=$!
VPORT=$(free_port)
mkdir -p "$W/vanilla"
printf 'eula=true\n' >"$W/vanilla/eula.txt"
printf '%s\n' online-mode=false "server-port=$VPORT" level-type=flat generate-structures=false view-distance=4 gamemode=creative spawn-monsters=false \
    spawn-animals=true spawn-protection=0 difficulty=easy >"$W/vanilla/server.properties"
printf '[{"uuid":"%s","name":"Summoner","level":4,"bypassesPlayerLimit":false}]\n' \
    "$(python3 -I -c 'import hashlib,uuid;print(uuid.UUID(bytes=hashlib.md5(b"OfflinePlayer:Summoner").digest(),version=3))')" >"$W/vanilla/ops.json"
mkfifo "$W/console"
(cd "$W/vanilla" && exec "$JAVA" -Xmx2G -jar "$JARS/server-1.20.1.jar" nogui <"$W/console" >"$W/vanilla.out" 2>&1) &
VPID=$!
exec 3>"$W/console"
wait_line "$W/firn.out" listening 30 || { fail "firn did not start"; exit 1; }
wait_line "$W/vanilla.out" 'Done (' 180 || { fail "vanilla did not start"; exit 1; }

timeout 90 node tools/mc/server/summon_bot.cjs 127.0.0.1 "$VPORT" >"$W/vanilla.facts" 2>&1
timeout 90 node tools/mc/server/summon_bot.cjs 127.0.0.1 "$PORT" >"$W/firn.facts" 2>&1
sed 's/^/  vanilla: /' "$W/vanilla.facts"
if [ "$(wc -l <"$W/vanilla.facts")" -eq 4 ] && diff "$W/vanilla.facts" "$W/firn.facts" >"$W/diff"; then
    pass "summon facts equal vanilla"
else
    fail "summon facts differ:"; cat "$W/diff"
fi
SUMMON_NEG=1 timeout 90 node tools/mc/server/summon_bot.cjs 127.0.0.1 "$PORT" >"$W/neg.facts" 2>&1
if { diff "$W/vanilla.facts" "$W/neg.facts" || true; } | grep >/dev/null -c '^> plain_tnt exploded_soon=false'; then
    pass "negative control: a fused TNT is noticed"
else
    fail "negative control did not fail as expected"; cat "$W/neg.facts"
fi
exit $ERR
