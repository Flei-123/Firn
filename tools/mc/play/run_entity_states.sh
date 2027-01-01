#!/usr/bin/env bash
# tools/mc/play/run_entity_states.sh [off] -- what the metadata and link packets of the official 1.20.1 server do to the
# player's own view and between entities: burning and freezing overlays, leash. `off` is the negative control (overlays
# switched off, no leash tied; must fail). Prints `RESULT mc-play-entity-states: ok|FAIL`.
set -uo pipefail
GATE=mc-play-entity-states
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_OVERLAYS_OFF=1
export MCPLAY_ENT_LOG=1

MOB='NoAI:1b,Silent:1b,PersistenceRequired:1b'
world_up
client_up 120
cmd "setblock 3 -60 4 minecraft:oak_fence"
if [ "$MODE" = off ]; then cmd "summon minecraft:iron_golem -1.5 -60 4.5 {$MOB}"
else cmd "summon minecraft:iron_golem -1.5 -60 4.5 {$MOB,Leash:{X:3,Y:-60,Z:4}}"; fi
sleep 8
shot leash
cmd "gamemode survival WorldA"
cmd "effect give WorldA minecraft:resistance 100 4 true"
# frost comes first: powder snow melts away under a burning player
# at head height: a block at the feet would only be stood on
cmd "setblock 0 -59 0 minecraft:powder_snow"
sleep 10
shot freezing
cmd "setblock 0 -59 0 minecraft:air"
sleep 8
cmd "setblock 0 -61 0 minecraft:netherrack"
cmd "setblock 0 -60 0 minecraft:fire"
sleep 3
shot burning
FIRE=$(count burning 'r > 180 and 60 < g < r - 20 and b < 100')
# the cyan of the frost outline; the pale inside of the snow block around the head has almost none of it
FROST=$(count freezing 'b > 180 and g > 180 and b - r > 60')
echo "  fire pixels=$FIRE frost pixels=$FROST"
grep -q 'entity decor leash ' "$W/a.out" || bad "no leash drawn"
[ "$FIRE" -gt 8000 ] || bad "no flames in front of the burning player"
[ "$FROST" -gt 4000 ] || bad "no frost over the freezing player"
grep -o "frozen=[0-9]*" "$W/a.out" | sort -t= -k2 -n | tail -1
finish
