#!/usr/bin/env bash
# tools/mc/capes/run_cape_math.sh [off] -- the cape's trailing point, swing angles and box corners against vanilla's own
# Player.moveCloak, PlayerModel and CapeLayer (client jar). `off` hangs the cape straight down and must fail.
# Prints `RESULT mc-cape-math: ok|FAIL`.
set -uo pipefail
GATE=mc-cape-math
MODE=${1:-on}
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
CAPES="$ROOT/tools/mc/capes"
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
"$JDK/bin/javac" -nowarn -d "$W/cls" "$W/stub/javax/annotation/Nullable.java" -cp "$CP" "$CAPES/CapeOracle.java" || fail "oracle build"
(cd "$W" && "$JDK/bin/java" -cp "$CP$W/cls" CapeOracle "$CAPES/cases.txt" > oracle.txt 2> java.err) || {
    grep -ah -A8 "Exception\|Caused" "$W/java.err" "$W/oracle.txt" | head -30
    fail "oracle run"
}
FIRNLIB="$ROOT/lib" "${FIRNC:?set FIRNC}" "$CAPES/cape_probe.fi" -o "$W/probe" || fail "probe build"
[ "$MODE" = off ] && export CAPE_OFF=1
CAPE_CASES="$CAPES/cases.txt" "$W/probe" > "$W/probe.txt" || fail "probe run"
PYTHONDONTWRITEBYTECODE=1 python3 -I "$CAPES/compare.py" "$W/oracle.txt" "$W/probe.txt" "$CAPES/cases.txt" || fail "cape differs from vanilla"
echo "RESULT $GATE: ok"
