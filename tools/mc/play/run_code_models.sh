#!/usr/bin/env bash
# tools/mc/play/run_code_models.sh [off|gl|vk] -- entities whose model is code in vanilla, on the official 1.20.1 server:
# evoker fangs, shulker bullet, llama spit, wither skull, leash knot, dragon fireball, fishing bobber. Each must be drawn
# by its drawer (drawer numbers of lib/mc/client/objects/kinds.fi). `off` keeps the placeholder boxes and must fail.
# Prints `RESULT mc-play-code-models: ok|FAIL`.
set -uo pipefail
GATE=mc-play-code-models
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_OBJECT_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk

world_up
client_up 120
cmd "difficulty easy"
cmd "setblock 3 -60 6 minecraft:oak_fence"
cmd "summon minecraft:leash_knot 3 -60 6"
cmd "summon minecraft:shulker_bullet 1.5 -59 5 {NoGravity:1b,Steps:0}"
cmd "summon minecraft:llama_spit 0 -59 5 {NoGravity:1b}"
cmd "summon minecraft:wither_skull -1.5 -59 5"
cmd "summon minecraft:dragon_fireball -3 -59 6"
cmd "give WorldA minecraft:fishing_rod"
sleep 3
WIN=$(xdotool search --name . 2>/dev/null | tail -1)
xdotool mousemove --window "$WIN" 320 180
xdotool mousedown 3
sleep 0.2
xdotool mouseup 3
sleep 1
# fangs live for one second, so they come last
cmd "summon minecraft:evoker_fangs -0.5 -60 3.5"
sleep 0.5
shot code_models
sleep 2
grep -E 'mcplay: object models' "$W/a.out" | sort -t= -k2 -n
for k in 24:evoker_fangs 25:shulker_bullet 26:llama_spit 27:wither_skull 28:leash_knot 29:fishing_bobber 30:dragon_fireball; do
    grep -q "object models kind=${k%%:*} " "$W/a.out" || bad "no ${k#*:} drawn"
done
finish
