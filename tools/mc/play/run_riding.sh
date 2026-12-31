#!/usr/bin/env bash
# tools/mc/play/run_riding.sh -- mcplay rides a boat, a saddled horse and a minecart on the official 1.20.1 server. Checks:
# top speeds against the vanilla formulas (boat 0.4, horse with speed 0.25 = 0.5396 blocks/tick), horse jump, the server
# agrees with the client position, no correction, sneak dismounts, the minecart carries the player.
# Negative control: MCPLAY_RIDE_OFF=1 must give "FAIL  boat: no ride start". Start it via heavy (java server).
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-riding
. tools/mc/play/move_env.sh
build_mcplay
start_server creative spawn-animals=true
start_display
start_client PRide 200 ${RIDE_CLIENT_ENV:-}
sleep 4
say_server "fill -6 -61 6 6 -61 90 water"
say_server "tp PRide 0.5 -60 3.5 0 10"
sleep 3
xdotool mousemove 320 180 2>/dev/null
count() { grep -cE "$1" "$W/run.out" 2>/dev/null; }
wait_count() { local i; for i in $(seq 1 "$3"); do [ "$(count "$1")" -ge "$2" ] && return 0; sleep 1; done; return 1; }
server_pos() { local n; n=$(wc -l < "$W/server.log"); say_server "data get entity @e[type=$1,limit=1] Pos"; sleep 2; tail -n +"$n" "$W/server.log" | grep -oE "\[-?[0-9.]+d, -?[0-9.]+d, -?[0-9.]+d\]" | tail -1 | tr -d '[]d,'; }
# largest horizontal move in 5 ticks (mm), and the rise, of the poslog rows behind line $1
step5() { tail -n +"$1" "$W/run.out" | python3 -I -c '
import re, sys
rows = [tuple(int(v) for v in m.groups()) for m in re.finditer(r"poslog tick=(\d+) tp=\d+ x=(-?\d+) y=(-?\d+) z=(-?\d+)", sys.stdin.read())]
steps = [((b[1]-a[1])**2 + (b[3]-a[3])**2) ** 0.5 for a, b in zip(rows, rows[1:]) if b[0]-a[0] == 5]
ys = [r[2] for r in rows]
print(int(max(steps, default=0)), (max(ys) - ys[0]) if ys else 0, (rows[-1][3] - rows[0][3]) if rows else 0)'; }
mark() { echo $(( $(wc -l < "$W/run.out") + 1 )); }
within() { [ "$1" -ge "$2" ] && [ "$1" -le "$3" ]; }
last_pos_mm() { grep -oE "poslog tick=[0-9]+ tp=[0-9]+ x=-?[0-9]+ y=-?[0-9]+ z=-?[0-9]+" "$W/run.out" | tail -1 | sed -E 's/.* x=(-?[0-9]+) y=(-?[0-9]+) z=(-?[0-9]+)/\1 \3/'; }
agrees() { # <label> <entity type>: server vehicle position within 0.6 blocks of the rider
    local sx sy sz cx cz
    read -r sx sy sz <<< "$(server_pos "$2")"; read -r cx cz <<< "$(last_pos_mm)"
    echo "  $1: server x=$sx z=$sz client_mm x=$cx z=$cz"
    python3 -I -c 'import sys; sx,sz,cx,cz=map(float,sys.argv[1:]); sys.exit(0 if abs(sx-cx/1000)<0.6 and abs(sz-cz/1000)<0.6 else 1)' "${sx:-999}" "${sz:-999}" "${cx:-0}" "${cz:-0}" || bad "$1: server and client disagree"
}
dismount() {
    local had; had=$(count "ride stop")
    xdotool keydown shift; sleep 2; xdotool keyup shift
    wait_count "ride stop" $(( had + 1 )) 15 || bad "$1: sneak does not dismount"
}

# boat
say_server "summon boat 0.5 -60 9.5"
sleep 3
say_server "ride PRide mount @e[type=boat,limit=1]"
if wait_count "ride start .* mode=1" 1 20; then
    sleep 2; M=$(mark)
    xdotool keydown w; sleep 4; shot boat; xdotool keyup w
    sleep 3
    read -r STEP RISE DZ <<< "$(step5 "$M")"
    echo "  boat: top 5-tick step ${STEP} mm, dz ${DZ} mm"
    within "$STEP" 1900 2050 || bad "boat: top speed $STEP mm per 5 ticks, vanilla 2000"
    agrees boat boat
    dismount boat
else
    bad "boat: no ride start"
fi
say_server "kill @e[type=boat]"
say_server "kill @e[type=item]"

# horse
say_server "tp PRide 30.5 -60 3.5 0 10"
sleep 3
say_server 'summon horse 30.5 -60 6.5 {Tame:1b,NoAI:1b,Rotation:[0f,0f],SaddleItem:{id:"minecraft:saddle",Count:1b},Attributes:[{Name:"minecraft:generic.movement_speed",Base:0.25},{Name:"minecraft:horse.jump_strength",Base:0.7}]}'
sleep 3
say_server "ride PRide mount @e[type=horse,limit=1]"
if wait_count "ride start .* mode=2" 1 20; then
    sleep 2; M=$(mark)
    xdotool keydown w; sleep 4; shot horse; xdotool keyup w
    sleep 3
    read -r STEP RISE DZ <<< "$(step5 "$M")"
    echo "  horse: top 5-tick step ${STEP} mm, dz ${DZ} mm"
    within "$STEP" 2550 2800 || bad "horse: top speed $STEP mm per 5 ticks, vanilla 2698"
    M=$(mark)
    xdotool keydown space; sleep 0.6; shot jumpbar; xdotool keyup space
    sleep 3
    read -r STEP RISE DZ <<< "$(step5 "$M")"
    echo "  horse: jump rise ${RISE} mm"
    [ "$RISE" -ge 900 ] || bad "horse: jump rose only $RISE mm"
    agrees horse horse
    dismount horse
else
    bad "horse: no ride start"
fi
say_server "kill @e[type=horse]"
say_server "kill @e[type=item]"

# minecart (server driven)
say_server "tp PRide 60.5 -60 3.5 0 10"
sleep 3
say_server "fill 60 -61 6 60 -61 60 redstone_block"
say_server "fill 60 -60 6 60 -60 60 powered_rail"
say_server "summon minecart 60.5 -60 7.5"
sleep 2
M=$(mark)
say_server "ride PRide mount @e[type=minecart,limit=1]"
if wait_count "ride start .* mode=0" 1 20; then
    say_server "data merge entity @e[type=minecart,limit=1] {Motion:[0.0d,0.0d,0.4d]}"
    sleep 6; shot minecart
    read -r STEP RISE DZ <<< "$(step5 "$M")"
    echo "  minecart: carried dz ${DZ} mm"
    [ "$DZ" -ge 8000 ] || bad "minecart: the player was carried only $DZ mm"
    dismount minecart
else
    bad "minecart: no ride start"
fi
grep -E "mcplay: ride" "$W/run.out" | head -20
grep -q "ride corrected" "$W/run.out" && bad "the server corrected the vehicle"
finish
