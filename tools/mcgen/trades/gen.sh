#!/usr/bin/env bash
# tools/mcgen/trades/gen.sh [out.fi] -- dump VillagerTrades of the real 1.20.1 server classes and regenerate trade_data.fi.
# Env: MC_JARS (server jars), JDK25.
set -euo pipefail
cd "$(dirname "$0")/../../.."
OUT=${1:-lib/mc/server/mob/trade/trade_data.fi}
JARS=${MC_JARS:-/root/.w5/jars}
JDK25=${JDK25:-/root/tools/jdk25}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
unzip -qo "$JARS/server-1.20.1.jar" 'META-INF/libraries/*' -d "$W/j"
CP="$JARS/server-1.20.1-mojang.jar:$(find "$W/j/META-INF/libraries" -name '*.jar' | tr '\n' ':')"
mkdir "$W/c"
"$JDK25/bin/javac" -nowarn -XDignore.symbol.file -cp "$CP" -d "$W/c" tools/mcgen/trades/TradeDump.java
(cd "$W" && "$JDK25/bin/java" -cp "$W/c:$CP" TradeDump > dump.txt 2> err.txt) || { grep -h -m12 -E "Exception|^\s+at " "$W/dump.txt" "$W/err.txt"; exit 1; }
python3 -I tools/mcgen/trades/gen_trades.py "$W/dump.txt" "$OUT"
