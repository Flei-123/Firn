#!/usr/bin/env bash
# tools/mc/play/run_mob_models.sh [off|gl|vk] -- every living type of lib/mc/entity_models is summoned on the official
# 1.20.1 server and must be drawn as a textured model, not as boxes. `off` is the negative control (MCPLAY_ENTITY_SKINS=0,
# must fail). Prints `RESULT mc-play-mob-models: ok|FAIL`.
set -uo pipefail
GATE=mc-play-mob-models
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
[ "$MODE" = off ] && export MCPLAY_ENTITY_SKINS=0
export WORLD_PROPS="spawn-animals=true spawn-npcs=true"

STILL='NoAI:1b,Silent:1b,PersistenceRequired:1b,Invulnerable:1b,Rotation:[150f,0f],Size:1,IsImmuneToZombification:1b'
GEAR='ArmorItems:[{id:"iron_boots",Count:1b},{id:"iron_leggings",Count:1b},{id:"diamond_chestplate",Count:1b},{id:"golden_helmet",Count:1b}],HandItems:[{id:"iron_sword",Count:1b},{}]'
PER_ROW=6
# too large to share a picture
BIG=(ghast ender_dragon wither giant)
mapfile -t ALL < <(PYTHONDONTWRITEBYTECODE=1 python3 -c 'import sys; sys.path.insert(0, "tools/mc/models"); import mobs; print("\n".join(mobs.MOBS))')
SMALL=()
for m in "${ALL[@]}"; do [[ " ${BIG[*]} " == *" $m "* ]] || SMALL+=("$m"); done

# group <picture> <gear 0|1> <mob...>
group() {
    local name=$1 gear=$2 i=0 m extra
    shift 2
    cmd "kill @e[type=!player]"
    sleep 2
    local from
    from=$(wc -l < "$W/a.out")
    for m in "$@"; do
        extra=""
        [ "$gear" = 1 ] && extra=",$GEAR"
        cmd "summon minecraft:$m $(python3 -I -c "print(6.0 - ($i % $PER_ROW) * 2.4, -60, 9.5 + ($i // $PER_ROW) * 4)") {$STILL$extra}"
        i=$((i + 1))
    done
    sleep 5
    shot "$name"
}

# the count is the most mobs ever drawn in one frame, so each group must beat the one before it: smallest first
most_drawn() { { echo drawn=0; grep -o 'mob models drawn=[0-9]*' "$W/a.out"; } | tail -1 | cut -d= -f2; }

world_up
client_up 150
cmd "difficulty easy"
cmd "gamerule doMobLoot false"
group humans 1 zombie husk drowned skeleton stray wither_skeleton piglin piglin_brute zombified_piglin zombie_villager
[ "$(most_drawn)" -ge 10 ] 2>/dev/null || bad "humanoids: ${ALL[0]} group drawn=$(most_drawn) of 10"
REST=()
for m in "${SMALL[@]}"; do
    case " zombie husk drowned skeleton stray wither_skeleton piglin piglin_brute zombified_piglin zombie_villager " in
        *" $m "*) ;;
        *) REST+=("$m") ;;
    esac
done
at=0
for n in 12 18 18 18; do
    [ $at -lt ${#REST[@]} ] || break
    part=("${REST[@]:$at:$n}")
    group "mobs$at" 0 "${part[@]}"
    at=$((at + n))
    [ $at -gt 12 ] && [ "$(most_drawn)" -lt ${#part[@]} ] && bad "group at $at: drawn=$(most_drawn) of ${#part[@]}"
done
i=0
for m in "${BIG[@]}"; do
    cmd "kill @e[type=!player]"
    sleep 2
    cmd "summon minecraft:$m 0.5 -58 24 {$STILL}"
    sleep 4
    shot "big_$m"
done
grep -E 'mob texture missing' "$W/a.out" && bad "a texture is missing"
[ "$(most_drawn)" -ge 18 ] 2>/dev/null || bad "at most $(most_drawn) mobs drawn as models"
finish
