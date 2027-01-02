#!/usr/bin/env bash
# tools/mc/play/run_unicode_text.sh [off|gl|vk|uniform|uniform-off] -- text beyond ASCII (accented, Greek, Cyrillic, CJK, Hangul, symbols) on
# signs, as title, action bar and in chat, mcplay against the real 1.20.1 client, glyph pixels region by region. `off` gives
# mcplay no unihex font (negative control, must fail with "text differs"). `uniform` sets "Force Unicode Font" in both
# clients; `uniform-off` only in vanilla (negative control).
set -uo pipefail
GATE=mc-play-unicode-text
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
. tools/mc/play/vanilla_client.sh
. tools/mc/play/font_assets.sh
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
# its own settings: the gate must not read the user's options.txt
export MCPLAY_CONFIG="$W/m.cfg"
printf 'name=WorldA\nprotocol=763\n' > "$MCPLAY_CONFIG"
echo version:3465 > "$W/options.txt"
case "$MODE" in uniform*) export VAN_OPTIONS=forceUnicodeFont:true ;; esac
[ "$MODE" = uniform ] && echo forceUnicodeFont:true >> "$W/options.txt"
LIMIT=${TEXT_LIMIT:-80}

sign() { # x, four lines as JSON string contents
    cmd "setblock $1 -59 3 minecraft:oak_wall_sign[facing=north]{front_text:{messages:['{\"text\":\"$2\"}','{\"text\":\"$3\"}','{\"text\":\"$4\"}','{\"text\":\"$5\"}']}}"
}

place() {
    cmd "fill -2 -60 4 2 -57 4 minecraft:white_concrete"
    # \\u: SNBT turns it into the \u escape of the JSON text
    sign 1 'Gr\\u00fc\\u00df \\u0152uvre' '\\u00c9t\\u00e9 \\u00f1 \\u00e5' '\\u041f\\u0440\\u0438\\u0432\\u0435\\u0442' '\\u0395\\u03bb\\u03bb\\u03ac\\u03b4\\u03b1'
    sign 0 '\\u4e2d\\u6587\\u6c49\\u5b57' '\\u65e5\\u672c\\u8a9e' '\\u3072\\u3089\\u304c\\u306a' '\\ud55c\\uae00'
    sign -1 '\\u2603 \\u2665 \\u266b' '\\u2190\\u2191\\u2192\\u2193' '\\u05d0\\u05d1\\u05d2' 'abc \\u0100\\u0142'
}

signs_scene() {
    # above the signs: a targeted sign would put the block outline into the picture
    cmd "tp $1 0.5 -60 1.2 0 -12"
    sleep 7
}

hud_scene() {
    cmd "tp $1 0.5 -50 0.5 0 -90"
    sleep 3
    cmd "title $1 times 0 600 0"
    cmd "title $1 subtitle {\"text\":\"Gr\\u00fc\\u00df \\u4e16\\u754c \\u041c\\u0438\\u0440\"}"
    cmd "title $1 title {\"text\":\"\\u4e2d\\u00c9\\u0416\\u03a9\\ud55c\"}"
    cmd "title $1 actionbar {\"text\":\"\\u65e5\\u672c \\u00e9t\\u00e9 \\u2665\"}"
    cmd "tellraw $1 {\"text\":\"\\u4e2d\\u6587 chat \\u00fcber \\u041f\\u0440\\u0438\\u0432\\u0435\\u0442 \\u2603\"}"
    cmd "tellraw $1 {\"text\":\"\\u0395\\u03bb\\u03bb\\u03ac\\u03b4\\u03b1 \\ud55c\\uae00 \\u3072\\u3089\\u304c\\u306a\",\"bold\":true}"
    sleep 1
}

check() { # picture prefix, then name x0 y0 x1 y1 colour
    python3 -I tools/mc/play/text_mask_compare.py "$W/mc_$1.png" "$W/van_$1.png" "$2" "$3" "$4" "$5" "$6" "$7" "$LIMIT" | tee "$W/cmp.txt"
    grep -q ' ok$' "$W/cmp.txt" || ERR=1
}

font_assets "$W/assets" || die "no unihex font files"
export VAN_ASSETS="$W/assets" MC_VANILLA_ASSETS="$W/assets" MC_VANILLA_INDEX=$FONT_INDEX
world_up
vanilla_available || die "no vanilla client in $VANREF"
place

vanilla_up || die "the vanilla client did not join"
vanilla_calm || die "a vanilla toast stayed on the screen"
cmd "gamemode creative $VAN_NAME"
cmd "item replace entity $VAN_NAME hotbar.8 with stick"
signs_scene "$VAN_NAME"; vanilla_shot van_signs
hud_scene "$VAN_NAME"; vanilla_shot van_hud
vanilla_down
sleep 2

[ "$MODE" = off ] && export MC_VANILLA_INDEX=none
client_up 60
signs_scene WorldA; shot mc_signs
hud_scene WorldA; shot mc_hud

if [ "${MODE#uniform}" = "$MODE" ]; then
    check signs sign_latin 170 200 272 300 dark
    check signs sign_cjk 272 200 368 300 dark
    check signs sign_symbols 368 200 470 300 dark
    check hud title 160 128 480 176 white
    check hud subtitle 160 180 480 220 white
    # upper half only: vanilla's own "Saved screenshot" chat line covers the rest
    check hud actionbar 240 284 400 293 white
    check hud chat 0 303 280 320 white
else
    # "Force Unicode Font" raises the GUI scale of this window from 1 to 2, so the HUD stands elsewhere. The signs are
    # compared above vanilla's "Saved screenshot" chat line.
    check signs sign_latin 170 200 272 261 dark
    check signs sign_cjk 272 200 368 261 dark
    check signs sign_symbols 368 200 470 261 dark
    check hud title 160 96 480 170 white
    check hud subtitle 160 195 480 215 white
    check hud actionbar 260 216 380 226 white
    check hud chat 0 246 290 280 white
fi

[ "$ERR" = 0 ] && echo "RESULT $GATE: ok" && exit 0
echo "RESULT $GATE: FAIL"
exit 1
