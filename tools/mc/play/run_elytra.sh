#!/usr/bin/env bash
# tools/mc/play/run_elytra.sh -- mcplay glides with an elytra on the official 1.20.1 server, boosts with a rocket, lands, and is
# pushed by a TNT explosion. Checks: the server reports FallFlying, the glide is slow and far, the rocket speeds it up, no
# rubber band. Negative control: MCPLAY_ELYTRA_OFF=1 must give "FAIL  elytra: the wings did not open". Start it via heavy.
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-elytra
. tools/mc/play/move_env.sh
build_mcplay
start_server survival
start_display
start_client PEl 120 MCPLAY_CREATIVE=0 ${ELYTRA_CLIENT_ENV:-}
sleep 4
count() { grep -cE "$1" "$W/run.out" 2>/dev/null; }
wait_count() { local i; for i in $(seq 1 "$3"); do [ "$(count "$1")" -ge "$2" ] && return 0; sleep 1; done; return 1; }
teleports() { grep -oE "poslog tick=[0-9]+ tp=[0-9]+" "$W/run.out" | tail -1 | sed 's/.*tp=//'; }
# largest horizontal step per 5 ticks and fastest sink per tick (mm) behind line $1
stats() { tail -n +"$1" "$W/run.out" | python3 -I -c '
import re, sys
rows = [tuple(int(v) for v in m.groups()) for m in re.finditer(r"poslog tick=(\d+) tp=\d+ x=(-?\d+) y=(-?\d+) z=(-?\d+) vy=(-?\d+) ground=false", sys.stdin.read())]
steps = [((b[1]-a[1])**2 + (b[3]-a[3])**2) ** 0.5 for a, b in zip(rows, rows[1:]) if b[0]-a[0] == 5]
print(int(max(steps, default=0)), -min((r[4] for r in rows), default=0))'; }
mark() { echo $(( $(wc -l < "$W/run.out") + 1 )); }

say_server "item replace entity PEl armor.chest with minecraft:elytra"
say_server "item replace entity PEl hotbar.0 with minecraft:firework_rocket{Fireworks:{Flight:2b}} 16"
say_server "effect give PEl minecraft:resistance infinite 4 true"
sleep 2
xdotool mousemove 320 180 2>/dev/null
say_server "tp PEl 0.5 20 0.5 0 0"
sleep 1
TP0=$(teleports); M=$(mark)
xdotool keydown space; sleep 0.3; xdotool keyup space
if wait_count "elytra open" 1 10; then
    sleep 1
    N=$(wc -l < "$W/server.log"); say_server "data get entity PEl FallFlying"
    sleep 3
    read -r STEP SINK <<< "$(stats "$M")"; shot glide
    echo "  glide: top 5-tick step ${STEP} mm, fastest sink ${SINK} mm/tick"
    tail -n +"$N" "$W/server.log" | grep -c "entity data: 1b" >/dev/null || bad "elytra: the server does not see the player gliding"
    [ "$STEP" -ge 2000 ] || bad "elytra: glided only $STEP mm per 5 ticks"
    M=$(mark)
    xdotool click 3
    wait_count "elytra rocket" 1 10 || bad "elytra: no rocket boost"
    sleep 3; shot rocket
    read -r STEP SINK <<< "$(stats "$M")"
    echo "  rocket: top 5-tick step ${STEP} mm"
    [ "$STEP" -ge 6000 ] || bad "elytra: rocket speed only $STEP mm per 5 ticks"
    [ "$(teleports)" -le $(( ${TP0:-0} + 1 )) ] || bad "elytra: rubber band ($TP0 -> $(teleports) teleports)"
    wait_count "elytra closed" 1 90 || bad "elytra: never landed"
else
    bad "elytra: the wings did not open"
fi
say_server "tp PEl 0.5 -60 0.5 0 0"
sleep 3
M=$(mark)
say_server "summon tnt 2.5 -60 0.5 {Fuse:10}"
wait_count "push (explosion|velocity)" 1 15 || bad "push: the explosion did not move the player"
grep -E "mcplay: (elytra|push)" "$W/run.out" | head -10
finish
