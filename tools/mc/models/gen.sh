#!/usr/bin/env bash
# Regenerates lib/mc/entity_models/data_*.fi from the Mojang-named client jar (model geometry is code, not an asset).
set -euo pipefail
cd "$(dirname "$0")"
JAR=${MC_CLIENT_MOJANG_JAR:-/root/.w5/jars/client-1.20.1-mojang.jar}
BUNDLE=${MC_SERVER_JAR:-/root/.w5/jars/server-1.20.1.jar}
JDK=${JDK25:-/root/tools/jdk25}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
mkdir "$W/lib" "$W/cls"
# the server bundle carries the libraries the client classes need to initialise
unzip -qoj "$BUNDLE" 'META-INF/libraries/*.jar' -d "$W/lib"
# the animation builder uses commons-compress, which only the client's library folder carries
COMPRESS=${MC_COMMONS_COMPRESS:-/root/.w5/vanref/libs/org/apache/commons/commons-compress/1.21/commons-compress-1.21.jar}
CP="$JAR:$COMPRESS:$(printf '%s:' "$W"/lib/*.jar)"
"$JDK/bin/javac" -d "$W/cls" -cp "$CP" DumpModels.java DumpAnimations.java
(cd "$W" && "$JDK/bin/java" -cp "$CP$W/cls" DumpModels > dump.txt 2> java.err) || { tail "$W/java.err"; exit 1; }
(cd "$W" && "$JDK/bin/java" -cp "$CP$W/cls" DumpAnimations > anim.txt 2> java.err) || { tail "$W/java.err"; exit 1; }
PYTHONDONTWRITEBYTECODE=1 python3 gen_models.py "$W/dump.txt" "$W/anim.txt"
# the tables must pass the format gate as generated
"${FIRNC:?set FIRNC}" --opt-level=release-fast ../../fmt/firnfmt.fi -o "$W/firnfmt"
"$W/firnfmt" -w ../../../lib/mc/entity_models/data_*.fi
