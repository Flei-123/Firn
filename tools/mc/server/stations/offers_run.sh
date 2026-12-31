#!/usr/bin/env bash
# tools/mc/server/stations/offers_run.sh -- enchanting table offers: 320 cases of the Firn algorithm against the 1.20.1 jar.
set -euo pipefail
cd "$(dirname "$0")/../../../.."
. tools/testkit/firnc.sh
export FIRNLIB=$PWD/lib
JARS=${MC_JARS:-/root/.w5/jars}
JDK25=${JDK25:-/root/tools/jdk25}
MOJ=${MC_MOJ:-$JARS/server-1.20.1-mojang.jar}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
unzip -qo "$JARS/server-1.20.1.jar" 'META-INF/libraries/*' -d "$W/j"
LIBS=$(find "$W/j/META-INF/libraries" -name '*.jar' | tr '\n' ':')
"$JDK25/bin/javac" --release 17 -nowarn -cp "$MOJ:$LIBS" -d "$W/c" tools/mc/server/stations/OfferDump.java
(cd "$W" && "$JDK25/bin/java" -cp "$W/c:$MOJ:$LIBS" OfferDump 2>/dev/null) | grep '|$' > "$W/vanilla"
"$FIRNC" --profile=app tools/mc/server/stations/offers_probe.fi -o "$W/probe"
"$W/probe" > "$W/firn"
if [ "$(wc -l < "$W/vanilla")" -ne 320 ]; then echo "FAIL  oracle printed $(wc -l < "$W/vanilla") of 320 cases"; exit 1; fi
if ! diff "$W/vanilla" "$W/firn" > "$W/diff"; then echo "FAIL  offers differ"; head -6 "$W/diff"; exit 1; fi
echo "  ok    320 offer cases identical to vanilla"
# Negative control: one changed cost must be noticed.
sed '1s/ 0 | *$\| |$/ 99 |/' "$W/firn" > "$W/broken"
if diff -q "$W/vanilla" "$W/broken" >/dev/null; then echo "FAIL  changed offer not detected"; exit 1; fi
echo "  ok    changed offer detected"
