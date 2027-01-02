#!/usr/bin/env bash
# tools/mc/dedi/console_run.sh [list] -- game and server commands typed into the console of firnmc-server answer like
# vanilla 1.20.1: the same lines (console_cmds.txt, execute_cmds.txt) go into both consoles while one player watches;
# log and chat must be equal.
# Env: FIRNC, MC_JARS, JAVA, CONSOLE_KEEP=<dir> keeps logs.
set -uo pipefail
cd "$(dirname "$0")/../../.."
REPO=$(pwd)
LIST=${1:-console_cmds.txt}
. tools/testkit/firnc.sh
export FIRNLIB="$REPO/lib"
. tools/mc/server/perf_env.sh
JARS=${MC_JARS:-/root/.w5/jars}
JAVA=${JAVA:-/root/tools/jdk25/bin/java}
W=$(mktemp -d)
PID=""; BOT=""
cleanup() {
    exec 3>&- 2>/dev/null
    for p in $PID $BOT; do kill -9 "$p" 2>/dev/null; done
    if [ -n "${CONSOLE_KEEP:-}" ]; then mkdir -p "$CONSOLE_KEEP" && cp -r "$W"/*.txt "$CONSOLE_KEEP"/ 2>/dev/null; fi
    rm -rf "$W"
}
trap cleanup EXIT

$FIRNC --opt-level=dev-fast -o "$W/firnmc-server" demos/firnmc-server/main.fi 2>"$W/err" || { fail "compile firnmc-server"; head -5 "$W/err"; exit 1; }

# The console's own lines of a log, without time stamps and the notices that come from players and saving.
console_lines() {
    sed -n '/MARK start/,/MARK end/p' "$1" | sed -E 's/^\[[^]]*\]( \[[^]]*\])?:? //; s/^INFO\]: //; s/\[Not Secure\] //' |
        sed -E 's/^The time is [0-9]+$/The time is #/' | grep -v -E 'MARK|joined the game|left the game|lost connection|logged in|UUID of player|ThreadedAnvil|All dimensions|Saving chunks|Can.t keep up|handleDisconnection|made the advancement'
}

run_side() { # name command...
    local side=$1 dir="$W/$1" port; shift
    mkdir -p "$dir"; port=$(free_port)
    printf '%s\n' online-mode=false "server-port=$port" level-type=minecraft:flat generate-structures=false view-distance=3 \
        spawn-protection=0 spawn-monsters=false spawn-animals=false max-players=7 >"$dir/server.properties"
    echo "eula=true" >"$dir/eula.txt"
    # firnmc-server reads item names and tags from the jar beside its settings.
    [ "$side" = firn ] && cp "$JARS/server-1.20.1.jar" "$dir/server.jar"
    mkfifo "$dir/console"; exec 3<>"$dir/console"
    (cd "$dir" && exec "$@" nogui <console >out.log 2>&1) &
    PID=$!
    wait_line "$dir/out.log" 'Done (' 180 || { fail "$side did not start"; tail -5 "$dir/out.log"; exit 1; }
    node tools/mc/dedi/console_bot.cjs 127.0.0.1 "$port" >"$W/$side.chat.txt" 2>"$W/$side.bot.txt" &
    BOT=$!
    wait_line "$dir/out.log" 'joined the game' 60 || { fail "$side: the bot did not join"; exit 1; }
    sleep 2
    echo "say MARK start" >&3
    while IFS= read -r line; do echo "$line" >&3; sleep 0.4; done <"tools/mc/dedi/$LIST"
    echo "say MARK end" >&3; sleep 1
    echo stop >&3
    for _ in $(seq 1 600); do kill -0 "$PID" 2>/dev/null || break; sleep 0.1; done
    kill -9 "$PID" "$BOT" 2>/dev/null; wait "$PID" "$BOT" 2>/dev/null; PID=""; BOT=""; exec 3>&-
    console_lines "$dir/out.log" >"$W/$side.log.txt"
    # The test bot reads no more chat from vanilla once it changed dimension, so its view ends there; the log goes on.
    grep -v -E 'MARK|made the advancement' "$W/$side.chat.txt" | sed '/ 64\.000000, /q' >"$W/$side.seen.txt"
}

run_side vanilla "$JAVA" -Xmx1G -jar "$JARS/server-1.20.1.jar"
run_side firn "$W/firnmc-server"

for part in log seen; do
    title="console log equals vanilla"; [ "$part" = seen ] && title="the watching player reads what vanilla shows"
    if [ "$(wc -l <"$W/vanilla.$part.txt")" -ge 12 ] && diff "$W/vanilla.$part.txt" "$W/firn.$part.txt" >"$W/$part.diff.txt"; then
        pass "$title ($(wc -l <"$W/vanilla.$part.txt") lines)"
    else
        fail "$title (< vanilla, > firn):"; head -40 "$W/$part.diff.txt"
    fi
done
# Negative control: one altered number must be reported.
sed 's/Set the time to 6000/Set the time to 6001/; s/count: 2/count: 7/; s/Gave 1 \[Diamond\]/Gave 7 [Diamond]/' "$W/firn.log.txt" >"$W/neg.txt"
if ! diff -q "$W/vanilla.log.txt" "$W/neg.txt" >/dev/null && grep -q 'count: 7\|to 6001\|Gave 7 ' "$W/neg.txt"; then pass "negative control: a changed reply is noticed"; else fail "negative control did not fail as expected"; fi
[ "$ERR" -eq 0 ] && echo "RESULT console: ok" || echo "RESULT console: FAIL"
exit "$ERR"
