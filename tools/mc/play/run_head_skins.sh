#!/usr/bin/env bash
# tools/mc/play/run_head_skins.sh [off|gl|vk] -- a player head with a profile skin as block and as hotbar icon, mcplay against
# the real 1.20.1 client. Both find the skin in their disk cache. `off` leaves mcplay's cache empty (negative control,
# must fail with "missing").
set -uo pipefail
GATE=mc-play-head-skins
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
. tools/mc/play/vanilla_client.sh
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
export MCPLAY_SKIN_CACHE="$W/skins"

scene() {
    cmd "clear $1"
    cmd "item replace entity $1 hotbar.1 with $HEAD"
    cmd "tp $1 0.5 -60 0.5 0 30"
    sleep 6
}

compare() {
    local name=$1 box=$2 tol=$3; shift 3
    python3 -I tools/mc/play/hue_compare.py "$W/mc.png" "$W/van.png" "$name" $box "$tol" "$@" | tee "$W/cmp.txt"
    grep -q FAIL "$W/cmp.txt" && ERR=1
}

world_up
vanilla_available || die "no vanilla client in $VANREF"
# a private assets folder: the fixture must not end up in the shared launcher installation
mkdir -p "$W/assets"
for d in "$VANREF"/assets/*; do [ "$(basename "$d")" = skins ] || ln -s "$d" "$W/assets/"; done
export VAN_ASSETS="$W/assets"
VALUE=$(python3 -I tools/mc/play/skin_fixture.py 0123456789abcdef0123456789abcdef "$MCPLAY_SKIN_CACHE" "$VAN_ASSETS") || die "skin fixture"
OWNER="{SkullOwner:{Id:[I;1,2,3,4],Properties:{textures:[{Value:\"$VALUE\"}]}}}"
HEAD="player_head$OWNER"
cmd "setblock 0 -60 2 minecraft:player_head[rotation=1]$OWNER"

vanilla_up || die "the vanilla client did not join"
vanilla_calm || die "a vanilla toast stayed on the screen"
cmd "gamemode creative $VAN_NAME"
scene "$VAN_NAME"; vanilla_shot van
vanilla_down
sleep 2

[ "$MODE" = off ] && rm -rf "$MCPLAY_SKIN_CACHE" && export MCPLAY_SKIN_CACHE="$W/empty"
client_up 60
scene WorldA; shot mc
compare head-block "240 120 400 300" 3 red yellow lime
compare head-icon "250 340 270 358" 2 red yellow lime
finish
