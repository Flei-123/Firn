#!/usr/bin/env bash
# tools/mc/play/run_animal_anims.sh [off] -- axolotl, panda, fox, parrot and attacking illagers against vanilla's own
# models and renderers (client jar), part by part. `off` leaves the layer pose and must fail.
# Prints `RESULT mc-play-animal-anims: ok|FAIL`.
set -uo pipefail
GATE=mc-play-animal-anims
MODE=${1:-on}
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
ANIMALS="$ROOT/tools/mc/animals"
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
# vanilla's classes are annotated with jsr305, which no jar of the bundle carries; javac only needs the name
mkdir -p "$W/stub/javax/annotation"
printf 'package javax.annotation;\npublic @interface Nullable {}\n' > "$W/stub/javax/annotation/Nullable.java"
"$JDK/bin/javac" -nowarn -d "$W/cls" "$W/stub/javax/annotation/Nullable.java" -cp "$CP" "$ANIMALS/AnimalOracle.java" || fail "oracle build"
(cd "$W" && "$JDK/bin/java" -cp "$CP$W/cls" AnimalOracle "$ANIMALS/cases.txt" > oracle.txt 2> java.err) || {
    grep -ah -A8 "Exception\|Caused" "$W/java.err" "$W/oracle.txt" | head -30
    fail "oracle run"
}
FIRNLIB="$ROOT/lib" "${FIRNC:?set FIRNC}" "$ANIMALS/animal_probe.fi" -o "$W/probe" || fail "probe build"
[ "$MODE" = off ] && export ANIM_OFF=1
ANIMAL_CASES="$ANIMALS/cases.txt" "$W/probe" > "$W/probe.txt" || fail "probe run"
PYTHONDONTWRITEBYTECODE=1 python3 "$ANIMALS/compare.py" "$W/oracle.txt" "$W/probe.txt" \
    "$ROOT/lib/mc/entity_models/data_names.fi" || fail "poses differ from vanilla"
echo "RESULT $GATE: ok"
