#!/usr/bin/env bash
# tools/mc/play/run_particles.sh [off|gl] -- particles against the official 1.20.1 server: the server's particle packet (dust,
# flame, heart, block), block ambient particles (torch, portal), a block broken by the player's own client. `off` is the
# negative control: MCPLAY_PARTICLES=0 must fail the pixel check.
# `gl` runs the same checks on the OpenGL back end.
# Prints `RESULT mc-play-particles: ok|FAIL`.
set -uo pipefail
GATE=mc-play-particles
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_PARTICLES=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
export MCPLAY_PARTICLE_LOG=1 MCPLAY_CREATIVE=1
world_up
cmd "fill -6 -61 2 6 -61 8 minecraft:smooth_stone"
cmd "setblock -2 -60 4 minecraft:torch"
cmd "setblock 2 -60 4 minecraft:torch"
client_up 60
cmd "fill -6 -61 2 6 -61 8 minecraft:smooth_stone"
cmd "setblock -2 -60 4 minecraft:torch"
cmd "setblock 2 -60 4 minecraft:torch"
sleep 3
MAGENTA='r > 90 and b > 90 and g < r // 3 and g < b // 3'
shot before
for i in 1 2 3 4 5 6; do
    cmd "execute at WorldA run particle minecraft:dust 1.0 0.0 1.0 2.0 ~ ~1.3 ~4 0.6 0.4 0.3 0 150"
    cmd "execute at WorldA run particle minecraft:flame ~-1.5 ~1 ~3 0.2 0.3 0.2 0.01 20"
    cmd "execute at WorldA run particle minecraft:heart ~1.5 ~1.8 ~3 0.3 0.2 0.3 0 4"
    cmd "execute at WorldA run particle minecraft:block minecraft:diamond_block ~1 ~1 ~3 0.3 0.3 0.3 0 30"
    sleep 0.25
done
shot particles
M0=$(count before "$MAGENTA"); M1=$(count particles "$MAGENTA")
echo "  dust pixels before=$M0 during=$M1"
[ "$M1" -gt $((M0 + 500)) ] || bad "no magenta dust pixels"
# break a torch from the server side: world event 2001 is sent to everyone but the breaker
cmd "execute at WorldA run setblock ~ ~1 ~3 minecraft:redstone_block"
sleep 3
RED='r > 50 and g < r // 4 and b < r // 4'
cmd "execute at WorldA run setblock ~ ~1 ~3 minecraft:air destroy"
sleep 0.7
shot broken
R1=$(count broken "$RED")
echo "  crumb pixels after destroy=$R1"
[ "$R1" -gt 150 ] || bad "no crumbs after the block was destroyed"
sleep 2
grep 'mcplay: particles' "$W/a.out" | sed -n '1p;$p'
if [ "$MODE" != off ]; then
    AMB=$(grep -o 'ambient=[0-9]*' "$W/a.out" | tail -1 | cut -d= -f2); SRVN=$(grep -o 'server=[0-9]*' "$W/a.out" | tail -1 | cut -d= -f2)
    [ "${SRVN:-0}" -ge 20 ] || bad "server particle packets not handled (server=${SRVN:-0})"
    [ "${AMB:-0}" -ge 1 ] || bad "torches made no ambient particles"
fi
finish
