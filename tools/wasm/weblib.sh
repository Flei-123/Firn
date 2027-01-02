#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0

WEB_MAIN_FONT=DejaVuSans.ttf.gz
WEB_PAGE_FONTS="Inter-Regular.ttf.gz,Inter-Medium.ttf.gz,Inter-SemiBold.ttf.gz,Inter-Bold.ttf.gz,DejaVuSansMono.ttf.gz"
WEB_SYSTEM_FONT_DIR=/usr/share/fonts/truetype/dejavu
WEB_TOOLS=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
WEB_ASSETS=""

# The originals behind the page's fonts (webfonts.py writes them as .gz).
web_font_sources() {
    printf '%s\n' "$WEB_TOOLS"/../../lib/fui/fonts/Inter-*.ttf "$WEB_SYSTEM_FONT_DIR/DejaVuSans.ttf" "$WEB_SYSTEM_FONT_DIR/DejaVuSansMono.ttf"
}

web_site_prepare() {
    local site=$1 data=$2
    mkdir -p "$site"
    cp "$ROOT/demos/webdemo/"{firn,webaria}.js "$site/"
    local fonts
    mapfile -t fonts < <(web_font_sources)
    python3 -I "$WEB_TOOLS/webfonts.py" "$site" "${fonts[@]}" || return 1
    cp "$WEB_TOOLS"/../../LICENSES/{Bitstream-Vera,Inter-OFL}.txt "$site/"
    WEB_ASSETS=""
    [ -d "$data" ] || return 0
    local f
    for f in "$data"/*; do
        [ -f "$f" ] || continue
        cp "$f" "$site/"
        WEB_ASSETS="${WEB_ASSETS:+$WEB_ASSETS,}$(basename "$f")"
    done
}

web_compile() {
    local wasm=$1 opt=$2
    shift 2
    "$FIRNC" --opt-level="$opt" --target=wasm32-browser -o "$wasm" "$@"
}

web_page_write() {
    local page=$1 title=$2 wasm_name=$3
    cat > "$page" <<HTML
<!doctype html>
<html><head><meta charset="utf-8"><title>$title</title>
<style>html,body{margin:0;background:#0e1014;overflow:hidden}canvas{display:block}</style></head>
<body><canvas id="firn" tabindex="0"></canvas>
<script src="firn.js" data-wasm="$wasm_name" data-font="$WEB_MAIN_FONT" data-fonts="$WEB_PAGE_FONTS" data-assets="$WEB_ASSETS"></script>
</body></html>
HTML
}

# web_shot SITE PAGE OUT W H LOG -- serves SITE, waits for the page's ready signal; fails on a blank picture.
web_shot() {
    local site=$1 page=$2 out=$3 w=$4 h=$5 log=$6
    python3 -I "$WEB_TOOLS/shot.py" "$site" "$page?w=$w&h=$h" "$out" "$w" "$h" >"$log" 2>&1
}
