#!/usr/bin/env bash
# tools/mcgen/blockdata/gen.sh <763|777> [out.fi] -- dump the block behaviour facts from the real server classes and regenerate mc_bdata_vNNN.fi.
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
SRC=tools/mcgen/blockdata
"$JDK25/bin/javac" -nowarn -cp "$CP" -d "$W/c" "$SRC/BlockDump.java" "$SRC/v$PROTOCOL/BlockApi.java"
(cd "$W" && "$JDK25/bin/java" -cp "$W/c:$CP" BlockDump > dump.txt 2> err.txt) || { tail -20 "$W/err.txt"; exit 1; }
if [ -n "${KEEP_DUMP:-}" ]; then cp "$W/dump.txt" "$KEEP_DUMP"; fi
# The tag files live in the version jar of the bundle, not in the remapped jar.
unzip -qo "$(find "$W/j/META-INF/versions" -name '*.jar')" 'data/minecraft/tags/*' -d "$W/data"
TAGS="$W/data/data/minecraft/tags/blocks"
[ -d "$TAGS" ] || TAGS="$W/data/data/minecraft/tags/block"
python3 -I "$SRC/gen_blockdata.py" "$W/dump.txt" "$TAGS" "$PROTOCOL" "${2:-lib/mc/v$PROTOCOL/mc_bdata_v$PROTOCOL.fi}" lib/mc/mc_bfamily.fi
