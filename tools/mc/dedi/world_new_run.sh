#!/usr/bin/env bash
# tools/mc/dedi/world_new_run.sh [flat] [normal] -- firnmc-server in an empty folder creates a world like vanilla 1.20.1:
# same level.dat settings for the same server.properties, the same terrain, vanilla opens it, and a restart keeps it.
# The normal case runs Firn with the noise stage only and compares it with vanilla's (fill_oracle.sh): that proves seed and
# generator arrived. Later stages belong to the worldgen gates; vanilla's own ore placement even varies between runs.
# Env: FIRNC, MC_JARS, JAVA, WORLD_KEEP=<dir> keeps logs.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
. tools/mc/server/perf_env.sh
JARS=${MC_JARS:-/root/.w5/jars}
JAVA=${JAVA:-/root/tools/jdk25/bin/java}
DATA="$REPO/tools/mcgen/worldgen/1.20.1"
CASES=${*:-flat normal}
W=$(mktemp -d)
PID=""
cleanup() {
    exec 3>&- 2>/dev/null
    [ -n "$PID" ] && kill -9 "$PID" 2>/dev/null
    if [ -n "${WORLD_KEEP:-}" ]; then mkdir -p "$WORLD_KEEP" && cp -r "$W"/* "$WORLD_KEEP"/ 2>/dev/null; fi
    rm -rf "$W"
}
trap cleanup EXIT

$FIRNC --opt-level=dev-fast -o "$W/firnmc-server" demos/firnmc-server/main.fi 2>"$W/err" || { fail "compile firnmc-server"; head -5 "$W/err"; exit 1; }

props() { # dir port level-type seed
    printf '%s\n' online-mode=false "server-port=$2" "level-type=$3" "level-seed=$4" generate-structures=false "worldgen-surface=$STAGES" "worldgen-carvers=$STAGES" "worldgen-features=$STAGES" view-distance=3 \
        spawn-protection=0 difficulty=hard gamemode=creative "worldgen-data=$DATA" spawn-monsters=false spawn-animals=false >"$1/server.properties"
    echo "eula=true" >"$1/eula.txt"
}
# start <dir> <command...>: a server with its console on fd 3, returns once it prints "Done (".
start() {
    local dir=$1; shift
    rm -f "$dir/console"; mkfifo "$dir/console"; exec 3<>"$dir/console"
    (cd "$dir" && exec "$@" <console >out.log 2>&1) &
    PID=$!
    wait_line "$dir/out.log" 'Done (' 180 || { fail "server in $dir did not start"; tail -5 "$dir/out.log"; exit 1; }
}
stop() {
    echo stop >&3
    for _ in $(seq 1 600); do kill -0 "$PID" 2>/dev/null || break; sleep 0.1; done
    kill -9 "$PID" 2>/dev/null; wait "$PID" 2>/dev/null; PID=""; exec 3>&-
}
start_vanilla() { start "$1" "$JAVA" -Xmx1G -jar "$JARS/server-1.20.1.jar" nogui; }
start_firn() { start "$1" "$W/firnmc-server" nogui; }
facts() { node tools/mc/dedi/world_facts.cjs "$1/world/level.dat"; }
# Chunk 0,0 as the client receives it.
chunk() { GEN_BOT_TIMEOUT_MS=60000 node tools/mc/wgen/gen_bot.cjs 127.0.0.1 "$1" 0 49 2>/dev/null; }
same() { # title file file
    if [ -s "$2" ] && diff "$2" "$3" >"$W/diff"; then pass "$1"; else fail "$1:"; head -8 "$W/diff"; fi
}

for CASE in $CASES; do
    case "$CASE" in
        flat) TYPE=minecraft:flat; SEED=12345; NUMBER=12345; STAGES=true ;;
        normal) TYPE=minecraft:normal; SEED=justin; NUMBER=-1148684527; STAGES=false ;;
        *) echo "unknown case $CASE"; exit 2 ;;
    esac
    V="$W/$CASE-vanilla"; F="$W/$CASE-firn"; O="$W/$CASE-opened"; mkdir -p "$V" "$F" "$O"
    VPORT=$(free_port); props "$V" "$VPORT" "$TYPE" "$SEED"
    start_vanilla "$V"
    echo "setworldspawn 8 120 8" >&3; sleep 1
    chunk "$VPORT" >"$W/$CASE.vanilla.chunk"
    stop
    FPORT=$(free_port); props "$F" "$FPORT" "$TYPE" "$SEED"
    start_firn "$F"
    chunk "$FPORT" >"$W/$CASE.firn.chunk"
    stop
    [ -s "$F/world/level.dat" ] || { fail "$CASE: no world was created"; continue; }
    facts "$V" >"$W/$CASE.vanilla.facts"; facts "$F" >"$W/$CASE.firn.facts"
    sed 's/^/  vanilla: /' "$W/$CASE.vanilla.facts"
    same "$CASE: level.dat settings equal vanilla" "$W/$CASE.vanilla.facts" "$W/$CASE.firn.facts"
    grep -q "seed=$NUMBER\$" "$W/$CASE.firn.facts" && pass "$CASE: seed $SEED is $NUMBER" || fail "$CASE: wrong seed"
    if [ "$CASE" = normal ]; then
        bash tools/mc/wgen/fill_oracle.sh "$W/$CASE.want" overworld "$NUMBER:0:0" >/dev/null 2>&1
        sed "s/^$NUMBER /0 /" "$W/$CASE.want" >"$W/$CASE.terrain"
    else
        cp "$W/$CASE.vanilla.chunk" "$W/$CASE.terrain"
    fi
    same "$CASE: chunk 0,0 equals vanilla" "$W/$CASE.terrain" "$W/$CASE.firn.chunk"

    cp -r "$F/world" "$O/world"
    OPORT=$(free_port); props "$O" "$OPORT" "$TYPE" ""
    start_vanilla "$O"
    echo seed >&3; echo "setworldspawn 8 120 8" >&3
    wait_line "$O/out.log" "Seed: \[$NUMBER\]" 30 && pass "$CASE: vanilla opens the Firn world with its seed" || fail "$CASE: vanilla reports another seed"
    chunk "$OPORT" >"$W/$CASE.opened.chunk"
    stop
    [ "$CASE" = normal ] || same "$CASE: vanilla generates in the Firn world what it generates in its own" "$W/$CASE.vanilla.chunk" "$W/$CASE.opened.chunk"

    props "$F" "$FPORT" "$TYPE" 999
    start_firn "$F"
    chunk "$FPORT" >"$W/$CASE.again.chunk"
    stop
    if grep -q 'Preparing level' "$F/out.log"; then fail "$CASE: restart created the world again"; else pass "$CASE: restart keeps the world"; fi
    same "$CASE: restart serves the same chunk despite another level-seed" "$W/$CASE.firn.chunk" "$W/$CASE.again.chunk"
done

# Negative control: a world of another seed must be reported.
STAGES=true
N="$W/negative"; mkdir -p "$N"; props "$N" "$(free_port)" minecraft:flat 999
start_firn "$N"; stop
facts "$N" >"$W/neg.facts"
printf 'worldgen generate_features=0 bonus_chest=0 seed=12345\n' >"$W/neg.want"
grep '^worldgen' "$W/neg.facts" >"$W/neg.got"
if { diff "$W/neg.want" "$W/neg.got" || true; } | grep >/dev/null '^> .*seed=999$'; then pass "negative control: another seed is noticed"; else fail "negative control did not fail as expected"; cat "$W/neg.got"; fi
[ "$ERR" -eq 0 ] && echo "RESULT world-new: ok" || echo "RESULT world-new: FAIL"
exit "$ERR"
