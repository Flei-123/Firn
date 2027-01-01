#!/usr/bin/env bash
# tools/mc/play/run_maps.sh [off|gl|vk] -- a map from the official 1.20.1 server in both hands and in an item frame, mcplay
# against the real client: the four colour quadrants must lie where vanilla draws them. `off` hands out a map number the
# server has no data for (negative control, must fail with "no map picture").
set -uo pipefail
GATE=mc-play-maps
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
. tools/mc/play/vanilla_client.sh
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
MAP=0
# allowed distance of a quadrant edge from vanilla's, in pixels of the 640 x 360 picture
TOLERANCE=${MAP_TOLERANCE:-6}

# stage <player>: the map in the main hand, the player looking down at it
hand_scene() {
    cmd "clear $1"
    cmd "item replace entity $1 weapon.mainhand with filled_map{map:$MAP}"
    cmd "tp $1 0.5 -60 0.5 0 60"
    sleep 5
}

hang_frame() {
    cmd "kill @e[type=minecraft:item_frame]"
    cmd "summon minecraft:item_frame 0.5 -59 2.5 {Facing:2b,Item:{id:\"minecraft:filled_map\",Count:1b,tag:{map:$MAP}}}"
}

frame_scene() {
    cmd "clear $1"
    cmd "tp $1 0.5 -60 0.5 0 0"
    sleep 5
}

# compare <name>: quadrant boxes of mc_<name> against van_<name>
compare() {
    python3 -I tools/mc/play/quadrants.py "$W/mc_$1.png" > "$W/mc.txt"
    python3 -I tools/mc/play/quadrants.py "$W/van_$1.png" > "$W/van.txt"
    local colour n x0 y0 x1 y1 vn a0 b0 a1 b1
    while read -r colour n x0 y0 x1 y1; do
        read -r vn a0 b0 a1 b1 <<< "$(awk -v c="$colour" '$1 == c { print $2, $3, $4, $5, $6 }' "$W/van.txt")"
        echo "  $1 $colour mcplay $n ($x0 $y0 $x1 $y1) vanilla $vn ($a0 $b0 $a1 $b1)"
        [ "$vn" -gt 200 ] || { bad "vanilla shows no $colour quadrant ($1)"; continue; }
        [ "$n" -gt $((vn / 2)) ] || { bad "no map picture: $colour missing ($1)"; continue; }
        for d in $((x0 - a0)) $((y0 - b0)) $((x1 - a1)) $((y1 - b1)); do
            [ "${d#-}" -le "$TOLERANCE" ] || { bad "$colour quadrant misplaced ($1)"; break; }
        done
    done < "$W/mc.txt"
}

world_up
vanilla_available || die "no vanilla client in $VANREF"
mkdir -p "$W/srv/world/data"
python3 -I tools/mc/play/map_fixture.py "$W/srv/world/data/map_0.dat" || die "map fixture"
cmd "fill -4 -61 3 4 -55 3 minecraft:stone"
hang_frame

vanilla_up || die "the vanilla client did not join"
vanilla_calm || die "a vanilla toast stayed on the screen"
cmd "gamemode creative $VAN_NAME"
hand_scene "$VAN_NAME"; vanilla_shot van_hand
frame_scene "$VAN_NAME"; vanilla_shot van_frame
vanilla_down
sleep 2

# the control shows mcplay a map the server has no data for
[ "$MODE" = off ] && { MAP=7; hang_frame; }
client_up 60
hand_scene WorldA; shot mc_hand
frame_scene WorldA; shot mc_frame
compare hand
compare frame
finish
