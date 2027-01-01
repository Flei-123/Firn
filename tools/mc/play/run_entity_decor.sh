#!/usr/bin/env bash
# tools/mc/play/run_entity_decor.sh [off|gl|vk] -- what hangs on mobs of the official 1.20.1 server: armour, held items,
# glow outline, flames, name tag, invisibility. `off` is the negative control (the mobs get none of it, must fail).
# Prints `RESULT mc-play-entity-decor: ok|FAIL`.
set -uo pipefail
GATE=mc-play-entity-decor
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
export MCPLAY_ENT_LOG=1
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

STILL='NoAI:1b,Silent:1b,PersistenceRequired:1b,Rotation:[180f,0f]'
GEAR='ArmorItems:[{id:"iron_boots",Count:1b},{id:"leather_leggings",Count:1b},{id:"diamond_chestplate",Count:1b},{id:"golden_helmet",Count:1b,tag:{Enchantments:[{id:"protection",lvl:1s}]}}],HandItems:[{id:"diamond_sword",Count:1b,tag:{Enchantments:[{id:"sharpness",lvl:1s}]}},{id:"torch",Count:1b}]'

world_up
client_up 120
cmd "difficulty easy"
if [ "$MODE" = off ]; then
    cmd "summon minecraft:zombie -2.5 -60 4.5 {$STILL}"
    cmd "summon minecraft:zombie 0.5 -60 4.5 {$STILL}"
    cmd "summon minecraft:skeleton 2.5 -60 4.5 {$STILL}"
else
    cmd "summon minecraft:zombie -2.5 -60 4.5 {$STILL,Glowing:1b,$GEAR}"
    cmd "summon minecraft:zombie 0.5 -60 4.5 {$STILL,Fire:2000s,$GEAR,ActiveEffects:[{Id:14,Duration:100000}]}"
    cmd "summon minecraft:skeleton 2.5 -60 4.5 {$STILL,CustomName:'\"Bessie the bones\"',CustomNameVisible:1b}"
fi
sleep 10
shot decor
grep -E 'mcplay: entity decor|mcplay: ent (data|equipment)' "$W/a.out" | head -20
for what in armour held glow fire name; do
    grep -q "entity decor $what " "$W/a.out" || bad "no $what drawn"
done
# flags 32 = invisible, 1 = on fire
grep -q 'flags=33 ' "$W/a.out" || bad "no invisible burning mob reported"
finish
