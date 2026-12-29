#!/usr/bin/env bash
# Extracts structure data from the user's own server jar; these are Mojang assets and must never be committed.
set -euo pipefail
JAR=${1:?usage: extract_struct_data.sh <server.jar> <data_dir>}
OUT=${2:?usage: extract_struct_data.sh <server.jar> <data_dir>}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

# Since 1.18 the server jar is a bundler that nests the real jar.
if unzip -qo "$JAR" 'META-INF/versions/*.jar' -d "$W/bundle" 2>/dev/null; then
    JAR=$(find "$W/bundle" -name '*.jar' | head -1)
fi
unzip -qo "$JAR" 'data/minecraft/worldgen/structure_set/*' -d "$W/data"
mkdir -p "$OUT"
rm -rf "$OUT/structure_set"
cp -r "$W/data/data/minecraft/worldgen/structure_set" "$OUT/structure_set"
