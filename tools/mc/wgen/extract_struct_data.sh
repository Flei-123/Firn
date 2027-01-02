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
unzip -qo "$JAR" 'data/minecraft/worldgen/*' 'data/minecraft/structures/*' 'data/minecraft/tags/*' \
    'data/minecraft/loot_tables/chests/*' -d "$W/data"
SRC="$W/data/data/minecraft"
mkdir -p "$OUT/tags/worldgen" "$OUT/tags/blocks"
for dir in structure_set structure template_pool processor_list; do
    rm -rf "${OUT:?}/$dir"
    cp -r "$SRC/worldgen/$dir" "$OUT/$dir"
done
rm -rf "$OUT/structures" "$OUT/tags/worldgen/biome" "$OUT/loot_tables/chests"
cp -r "$SRC/structures" "$OUT/structures"
mkdir -p "$OUT/loot_tables"
cp -r "$SRC/loot_tables/chests" "$OUT/loot_tables/chests"
cp -r "$SRC/tags/worldgen/biome" "$OUT/tags/worldgen/biome"
# The generator data already holds picked features and block tags; only the missing ones are added.
cp -rn "$SRC/tags/blocks/." "$OUT/tags/blocks/"
mkdir -p "$OUT/configured_feature" "$OUT/placed_feature"
cp -rn "$SRC/worldgen/configured_feature/." "$OUT/configured_feature/"
# A placed_feature file switches its biome feature on, so only the ones the generator ports are added: the multiface
# growths and the features template pools run.
for name in glow_lichen sculk_vein; do
    cp -n "$SRC/worldgen/placed_feature/$name.json" "$OUT/placed_feature/"
done
grep -rhoE '"feature": "minecraft:[a-z0-9_]+"' "$OUT/template_pool" | sed -E 's/.*minecraft:([a-z0-9_]+)"/\1/' | sort -u |
    while read -r name; do
        cp -n "$SRC/worldgen/placed_feature/$name.json" "$OUT/placed_feature/"
    done
