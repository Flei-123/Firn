#!/usr/bin/env bash
# tools/mcgen/mobdata/gen.sh <763|777> [out.fi] -- dump the entity type facts from the real server classes and regenerate mc_mobdata_vNNN.fi.
# Env: MC_JARS (server jars; server-1.20.1-mojang.jar holds the named 1.20.1 classes), JDK25, KEEP_DUMP=<file> keeps the text dump.
set -euo pipefail
cd "$(dirname "$0")/../../.."
PROTOCOL=${1:?usage: gen.sh <763|777> [out.fi]}
JARS=${MC_JARS:-/root/.w5/jars}
JDK25=${JDK25:-/root/tools/jdk25}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
case "$PROTOCOL" in
763) BUNDLE=server-1.20.1.jar ;;
777) BUNDLE=server-26.3.jar ;;
*) echo "no server jar known for protocol $PROTOCOL"; exit 2 ;;
esac
unzip -qo "$JARS/$BUNDLE" 'META-INF/libraries/*' 'META-INF/versions/*' -d "$W/j"
GAME=$(find "$W/j/META-INF/versions" -name '*.jar')
[ "$PROTOCOL" = 763 ] && GAME="$JARS/server-1.20.1-mojang.jar"
CP="$GAME:$(find "$W/j/META-INF/libraries" -name '*.jar' | tr '\n' ':')"
mkdir "$W/c"
SRC=tools/mcgen/mobdata
"$JDK25/bin/javac" -nowarn -XDignore.symbol.file -cp "$CP" -d "$W/c" "$SRC/MobDump.java" "$SRC/v$PROTOCOL/MobApi.java" 2> >(grep -v sun.misc >&2)
(cd "$W" && "$JDK25/bin/java" -cp "$W/c:$CP" MobDump > dump.txt 2> err.txt) || { tail -20 "$W/err.txt"; exit 1; }
grep "^W " "$W/dump.txt" || true
if [ -n "${KEEP_DUMP:-}" ]; then cp "$W/dump.txt" "$KEEP_DUMP"; fi
python3 "$SRC/gen_mobdata.py" "$W/dump.txt" "$PROTOCOL" "${2:-lib/mc/v$PROTOCOL/mc_mobdata_v$PROTOCOL.fi}"
