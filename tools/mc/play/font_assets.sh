#!/usr/bin/env bash
# tools/mc/play/font_assets.sh -- source it: font_assets <dir> builds an asset directory (index + objects) that holds the two
# unihex font files of 1.20.1 (index "5"), downloaded from Mojang once and checked by sha1. Nothing of it enters the repo.
# Env: VANREF (a launcher installation with assets/indexes/5.json), MC_FONT_CACHE (where downloads are kept).
FONT_INDEX=5
MC_FONT_CACHE=${MC_FONT_CACHE:-/root/.w5/font-assets}

font_assets() {
    local out=$1 src=${VANREF:-/root/.w5/vanref}/assets/indexes/$FONT_INDEX.json name hash at
    [ -f "$src" ] || src=$MC_FONT_CACHE/indexes/$FONT_INDEX.json
    [ -f "$src" ] || return 1
    mkdir -p "$out/indexes" && cp "$src" "$out/indexes/" || return 1
    for name in minecraft/font/include/unifont.json minecraft/font/unifont.zip; do
        hash=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["objects"][sys.argv[2]]["hash"])' "$src" "$name") || return 1
        at=objects/${hash:0:2}/$hash
        if ! echo "$hash  $MC_FONT_CACHE/$at" | sha1sum -c --status 2>/dev/null; then
            mkdir -p "$MC_FONT_CACHE/${at%/*}"
            curl -sf --max-time 60 -o "$MC_FONT_CACHE/$at" "https://resources.download.minecraft.net/${hash:0:2}/$hash" || return 1
            echo "$hash  $MC_FONT_CACHE/$at" | sha1sum -c --status || return 1
        fi
        mkdir -p "$out/${at%/*}" && cp "$MC_FONT_CACHE/$at" "$out/$at" || return 1
    done
}
