#!/usr/bin/env bash
# tools/mc/play/run_mob_decor.sh [off|gl|vk] -- state dependent model layers on the official 1.20.1 server: saddles, horse
# armour, collars, villager clothes, llama carpets. The client must load exactly the textures the server side state asks
# for. `off` summons the same mobs without that state and must fail. Prints `RESULT mc-play-mob-decor: ok|FAIL`.
set -uo pipefail
GATE=mc-play-mob-decor
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
export MCPLAY_ENT_LOG=1
export WORLD_PROPS="spawn-animals=true spawn-npcs=true"

STILL='NoAI:1b,Silent:1b,PersistenceRequired:1b,Invulnerable:1b,Rotation:[150f,0f]'
OWNER='Owner:[I;1,2,3,4]'
# summon <x> <entity> <extra nbt when the state is wanted>
summon() {
    local extra=$3
    [ "$MODE" = off ] && extra="Age:0"
    cmd "summon minecraft:$2 $1 -60 7 {$STILL,$extra}"
}
# want <texture below textures/entity>
want() {
    grep -q "mob texture assets/minecraft/textures/entity/$1.png" "$W/a.out" || bad "layer not drawn: $1"
}

world_up
client_up 150
cmd "difficulty easy"
summon 4.5 pig 'Saddle:1b'
summon 3 strider 'Saddle:1b'
summon 1.5 horse 'Tame:1b,SaddleItem:{id:"saddle",Count:1b},ArmorItem:{id:"diamond_horse_armor",Count:1b}'
summon 0 wolf "$OWNER,CollarColor:11b"
summon -1.5 cat "$OWNER,CollarColor:4b"
summon -3 villager 'VillagerData:{type:"minecraft:snow",profession:"minecraft:librarian",level:3}'
summon -4.5 llama 'DecorItem:{id:"lime_carpet",Count:1b}'
summon -6 zombie_villager 'VillagerData:{type:"minecraft:desert",profession:"minecraft:farmer",level:5}'
sleep 6
shot decor
want pig/pig_saddle
want strider/strider_saddle
want horse/armor/horse_armor_diamond
want wolf/wolf_collar
want cat/cat_collar
want villager/type/snow
want villager/profession/librarian
want villager/profession_level/gold
want llama/decor/lime
want zombie_villager/type/desert
want zombie_villager/profession/farmer
want zombie_villager/profession_level/diamond
grep -E 'mob texture missing' "$W/a.out" && bad "a texture is missing"
finish
