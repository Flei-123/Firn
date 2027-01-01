#!/usr/bin/env bash
# tools/mc/play/run_mob_anims.sh [off] -- the model animations against vanilla's own code (client jar): setupAnim of the
# entity-free models and the keyframe player, part by part. `off` leaves the layer pose and must fail.
# Prints `RESULT mc-play-mob-anims: ok|FAIL`.
set -uo pipefail
GATE=mc-play-mob-anims
MODE=${1:-on}
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
MODELS="$ROOT/tools/mc/models"
JAR=${MC_CLIENT_MOJANG_JAR:-/root/.w5/jars/client-1.20.1-mojang.jar}
BUNDLE=${MC_SERVER_JAR:-/root/.w5/jars/server-1.20.1.jar}
JDK=${JDK25:-/root/tools/jdk25}
COMPRESS=${MC_COMMONS_COMPRESS:-/root/.w5/vanref/libs/org/apache/commons/commons-compress/1.21/commons-compress-1.21.jar}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

fail() { echo "FAIL $1"; echo "RESULT $GATE: FAIL"; exit 1; }

mkdir "$W/lib" "$W/cls"
unzip -qoj "$BUNDLE" 'META-INF/libraries/*.jar' -d "$W/lib" || fail "no server jar"
CP="$JAR:$COMPRESS:$(printf '%s:' "$W"/lib/*.jar)"
"$JDK/bin/javac" -d "$W/cls" -cp "$CP" "$MODELS/DumpModels.java" "$MODELS/AnimOracle.java" || fail "oracle build"
(cd "$W" && "$JDK/bin/java" -cp "$CP$W/cls" AnimOracle "$MODELS/anim_cases.txt" > oracle.txt 2> java.err) || {
    tail -5 "$W/java.err"
    fail "oracle run"
}
FIRNLIB="$ROOT/lib" "${FIRNC:?set FIRNC}" "$MODELS/anim_probe.fi" -o "$W/probe" || fail "probe build"
[ "$MODE" = off ] && export ANIM_OFF=1
"$W/probe" > "$W/probe.txt" || fail "probe run"
PYTHONDONTWRITEBYTECODE=1 python3 "$MODELS/anim_compare.py" "$W/oracle.txt" "$W/probe.txt" \
    "$ROOT/lib/mc/entity_models/data_names.fi" || fail "poses differ from vanilla"
echo "RESULT $GATE: ok"
