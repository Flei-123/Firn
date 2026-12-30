#!/usr/bin/env bash
# Extracts structure data from the user's own server jar; these are Mojang assets and must never be committed.
set -euo pipefail
USAGE="usage: extract_struct_data.sh <server.jar> <data_dir>"
JAR=${1:?$USAGE}
OUT=${2:?$USAGE}
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

# Since 1.18 the server jar is a bundler that nests the real jar.
if unzip -qo "$JAR" 'META-INF/versions/*.jar' -d "$W/bundle" 2>/dev/null; then
    JAR=$(find "$W/bundle" -name '*.jar' | head -1)
fi
unzip -qo "$JAR" 'data/minecraft/worldgen/*' 'data/minecraft/structures/*' 'data/minecraft/tags/*' -d "$W/data"
SRC="$W/data/data/minecraft"
mkdir -p "$OUT/tags/worldgen" "$OUT/tags/blocks"
for dir in structure_set structure template_pool processor_list; do
    rm -rf "${OUT:?}/$dir"
    cp -r "$SRC/worldgen/$dir" "$OUT/$dir"
done
rm -rf "$OUT/structures" "$OUT/tags/worldgen/biome"
cp -r "$SRC/structures" "$OUT/structures"
cp -r "$SRC/tags/worldgen/biome" "$OUT/tags/worldgen/biome"
# The generator data already holds picked features and block tags; only the missing ones are added.
cp -rn "$SRC/tags/blocks/." "$OUT/tags/blocks/"
for dir in placed_feature configured_feature; do
    mkdir -p "$OUT/$dir"
    cp -rn "$SRC/worldgen/$dir/." "$OUT/$dir/"
done
