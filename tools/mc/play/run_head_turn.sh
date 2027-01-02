#!/usr/bin/env bash
# tools/mc/play/run_head_turn.sh [off|gl|vk] -- mob head and body turning. Part 1: the client's facing code against vanilla's
# BodyRotationControl / tickHeadTurn (tools/mc/facing). Part 2: the official 1.20.1 server turns a standing zombie, the client
# must turn the head (rotate_head packet) and let the body follow. `off` breaks both and must fail.
# Prints `RESULT mc-play-head-turn: ok|FAIL`.
set -uo pipefail
GATE=mc-play-head-turn
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
export MCPLAY_FACING_LOG=1
export WORLD_PROPS="spawn-monsters=true"

CLIENT_JAR=${MC_CLIENT_MOJANG_JAR:-/root/.w5/jars/client-1.20.1-mojang.jar}
BUNDLE=${MC_SERVER_JAR:-/root/.w5/jars/server-1.20.1.jar}
JDK=${JDK25:-/root/tools/jdk25}
CASES="$PWD/tools/mc/facing/cases.txt"

against_vanilla() {
    mkdir "$W/lib" "$W/cls"
    unzip -qoj "$BUNDLE" 'META-INF/libraries/*.jar' -d "$W/lib" || die "no server jar"
    local cp
    cp="$CLIENT_JAR:$(printf '%s:' "$W"/lib/*.jar)"
    "$JDK/bin/javac" -nowarn -d "$W/cls" -cp "$cp" tools/mc/facing/FacingOracle.java 2>"$W/javac.err" || die "oracle build"
    (cd "$W" && "$JDK/bin/java" -cp "$cp$W/cls" FacingOracle "$CASES" > oracle.txt 2> java.err) || { tail -5 "$W/java.err"; die "oracle run"; }
    $FIRNC --opt-level=dev-fast -o "$W/probe" tools/mc/facing/facing_probe.fi 2>"$W/err" || { head -10 "$W/err"; die "probe build"; }
    if [ "$MODE" = off ]; then FACING_OFF=1 FACING_CASES="$CASES" "$W/probe" > "$W/probe.txt"
    else FACING_CASES="$CASES" "$W/probe" > "$W/probe.txt"; fi || die "probe run"
    python3 -I tools/mc/facing/compare.py "$W/oracle.txt" "$W/probe.txt" || bad "angles differ from vanilla"
}

against_vanilla
world_up
client_up 90
cmd "difficulty easy" # peaceful would remove the zombie
cmd "summon minecraft:zombie 0.5 -60 5.5 {NoAI:1b,Silent:1b,PersistenceRequired:1b,Rotation:[0f,0f]}"
wait_for 'mcplay: facing id=[0-9]+ head=0 body=0' 20 || bad "the summoned zombie is not drawn looking south"
sleep 2
shot before
[ "$MODE" = off ] || cmd "tp @e[type=minecraft:zombie,limit=1] 0.5 -60 5.5 120 0"
# the body first keeps within the 75 degrees of the neck, later faces the same way
wait_for 'mcplay: facing id=[0-9]+ head=119 body=44' 20 || bad "the head did not turn ahead of the body"
wait_for 'mcplay: facing id=[0-9]+ head=119 body=119' 20 || bad "the body did not follow the head"
shot after
grep 'mcplay: facing' "$W/a.out" | tail -6
finish
