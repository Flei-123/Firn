#!/usr/bin/env bash
# Structure placement: Firn against vanilla 1.20.1, candidate chunks of every random_spread set.
set -uo pipefail
cd "$(dirname "$0")/../../.."
ROOT=$(pwd)
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
[ -x "$FIRNC" ] || FIRNC=/root/firn/compiler/target/release/firnc
export FIRNLIB="$ROOT/lib"
JARS=${MC_JARS:-/root/.w5/jars}
JDK25=${JDK25:-/root/tools/jdk25}
MOJ="$JARS/server-1.20.1-mojang.jar"
RANGE=${STRUCT_RANGE:-400}
SEEDS=${STRUCT_SEEDS:-"5 11 42 -7 123456789012 -9223372036854775807"}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

[ -s "$MOJ" ] || { echo "  SKIP  structures (no $MOJ; surface_oracle.sh creates it)"; exit 0; }
"$FIRNC" ${WG_OPT:+--opt-level=$WG_OPT} -o "$W/probe" tools/mc/wgen/structure_probe.fi 2>"$W/err" || { echo "  FAIL  compile structure_probe"; head -20 "$W/err"; exit 1; }
bash tools/mc/wgen/extract_struct_data.sh "$JARS/server-1.20.1.jar" "$W/data" || { echo "  FAIL  extract structure data"; exit 1; }

unzip -qo "$JARS/server-1.20.1.jar" 'META-INF/libraries/*' -d "$W/j"
CP="$MOJ:$(find "$W/j/META-INF/libraries" -name '*.jar' | tr '\n' ':')"
"$JDK25/bin/javac" --release 17 -nowarn -cp "$CP" -d "$W/c" tools/mc/wgen/oracle/WgStructureOracle.java || { echo "  FAIL  compile oracle"; exit 1; }
"$JDK25/bin/java" -cp "$W/c:$CP" WgStructureOracle "$W/ref.txt" "$RANGE" $SEEDS >"$W/jlog" 2>&1
[ -s "$W/ref.txt" ] || { echo "  FAIL  oracle produced nothing"; tail -5 "$W/jlog"; exit 1; }

"$W/probe" "$W/data" "$RANGE" $SEEDS >"$W/got.txt" || { echo "  FAIL  run structure_probe"; head -3 "$W/got.txt"; exit 1; }
if ! cmp -s "$W/ref.txt" "$W/got.txt"; then
    echo "  FAIL  structure placement differs"
    diff "$W/ref.txt" "$W/got.txt" | head -8
    exit 1
fi
echo "  ok    structure placement: $(wc -l < "$W/ref.txt") start chunks identical ($(cut -d' ' -f1 "$W/ref.txt" | sort -u | wc -l) sets, seeds $SEEDS, range $RANGE)"

# Negative control: a changed village salt must be noticed.
sed -i 's/10387312/10387311/' "$W/data/structure_set/villages.json"
"$W/probe" "$W/data" "$RANGE" $SEEDS >"$W/bad.txt"
if cmp -s "$W/ref.txt" "$W/bad.txt"; then
    echo "  FAIL  negative control stayed green"
    exit 1
fi
echo "  ok    negative control goes red"
