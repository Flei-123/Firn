#!/usr/bin/env bash
# tools/mc/server/path_oracle/run.sh [cases] [seed] -- path finding of the server against vanilla 1.20.1 WalkNodeEvaluator + PathFinder on random
#   grids; both solve the same maps and every path must be equal node for node. Negative control: a walker that dares no drop must differ.
# Env: MC_JARS, JDK25, PATH_KEEP=<dir> keeps cases and answers.
set -uo pipefail
cd "$(dirname "$0")/../../../.."
CASES=${1:-600}
SEED=${2:-1}
JARS=${MC_JARS:-/root/.w5/jars}
JDK25=${JDK25:-/root/tools/jdk25}
FIRNC=${FIRNC:-$(bash tools/mc/firnc.sh)}
export FIRNLIB="$PWD/lib"
HERE=tools/mc/server/path_oracle
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
unzip -qo "$JARS/server-1.20.1.jar" 'META-INF/libraries/*' -d "$W/j"
CP="$JARS/server-1.20.1-mojang.jar:$(find "$W/j/META-INF/libraries" -name '*.jar' | tr '\n' ':')"
mkdir "$W/c"
"$JDK25/bin/javac" -nowarn -XDignore.symbol.file -cp "$CP" -d "$W/c" $HERE/PathOracle.java $HERE/MapRegion.java $HERE/BlockTagLoader.java 2> "$W/javac.err" || { echo "  FAIL  compile oracle"; grep -v sun.misc "$W/javac.err" | head; exit 1; }
(cd "$W" && "$JDK25/bin/java" -cp "$W/c:$CP" PathOracle "$CASES" "$SEED" "$W/cases.txt" "$W/vanilla.txt" > java.out 2>&1) || { echo "  FAIL  oracle run"; grep -m8 -E "Exception|Error|at " "$W/java.out"; exit 1; }
$FIRNC -o "$W/probe" $HERE/path_probe.fi 2> "$W/firnc.err" || { echo "  FAIL  compile probe"; head -10 "$W/firnc.err"; exit 1; }
"$W/probe" "$W/cases.txt" "$W/firn.txt" || { echo "  FAIL  probe run"; exit 1; }
"$W/probe" "$W/cases.txt" "$W/wrong.txt" 0 || { echo "  FAIL  probe run"; exit 1; }
[ -n "${PATH_KEEP:-}" ] && mkdir -p "$PATH_KEEP" && cp "$W"/cases.txt "$W"/vanilla.txt "$W"/firn.txt "$PATH_KEEP"/
paths() { grep -v ' at ' "$1"; }
total=$(paths "$W/vanilla.txt" | wc -l)
same=$(paste -d'|' <(paths "$W/vanilla.txt") <(paths "$W/firn.txt") | awk -F'|' '$1 == $2' | wc -l)
long=$(paths "$W/vanilla.txt" | awk 'NF >= 8' | wc -l)
reach=$(paths "$W/vanilla.txt" | grep -c ' reach')
cells=$(grep -c ' at ' "$W/vanilla.txt")
echo "  maps $total, identical paths $same, reaching $reach, with 6+ nodes $long, neighbour lists $cells"
ERR=0
[ "$same" = "$total" ] && [ "$total" = "$CASES" ] || { echo "  FAIL  paths differ"; ERR=1; }
cmp -s "$W/vanilla.txt" "$W/firn.txt" || { echo "  FAIL  first difference:"; diff "$W/vanilla.txt" "$W/firn.txt" | grep -m2 -E '^[<>]' | cut -c1-300; ERR=1; }
wrong=$(paste -d'|' <(paths "$W/vanilla.txt") <(paths "$W/wrong.txt") | awk -F'|' '$1 != $2' | wc -l)
if [ "$wrong" -gt 0 ]; then echo "  ok    negative control: $wrong maps differ when the walker may not drop"; else echo "  FAIL  negative control not detected"; ERR=1; fi
exit $ERR
