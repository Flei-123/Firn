#!/usr/bin/env bash
# tools/mc/play/run_mount_inv.sh -- mcplay on the official 1.20.1 server: an unsaddled horse does not obey its rider, the
# inventory key opens the horse's window (2 slots, saddle and armor), and once saddled the horse walks without corrections.
# Negative control: MCPLAY_RIDE_OFF=1 must give "FAIL  no ride start". Start it via heavy (java server).
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-mount-inv
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
. tools/mc/play/move_env.sh
build_mcplay
start_server creative spawn-animals=true
start_display
MCPLAY_CONT_LOG=1 start_client PMount 200 ${RIDE_CLIENT_ENV:-}
sleep 4
xdotool mousemove 320 180 2>/dev/null
count() { grep -cE "$1" "$W/run.out" 2>/dev/null; }
wait_count() { local i; for i in $(seq 1 "$3"); do [ "$(count "$1")" -ge "$2" ] && return 0; sleep 1; done; return 1; }
last_z_mm() { grep -oE "poslog tick=[0-9]+ tp=[0-9]+ x=-?[0-9]+ y=-?[0-9]+ z=-?[0-9]+" "$W/run.out" | tail -1 | sed -E 's/.* z=(-?[0-9]+)/\1/'; }
walk() { # prints how far south the rider got in mm
    local from; from=$(last_z_mm)
    xdotool keydown w; sleep 2; xdotool keyup w
    sleep 2
    echo $(( $(last_z_mm) - from ))
}

say_server "tp PMount 0.5 -60 3.5 0 10"
sleep 3
say_server 'summon horse 0.5 -60 6.5 {Tame:1b,NoAI:1b,Rotation:[0f,0f],Attributes:[{Name:"minecraft:generic.movement_speed",Base:0.25}]}'
sleep 3
say_server "ride PMount mount @e[type=horse,limit=1]"
if wait_count "ride start .* mode=2" 1 20; then
    sleep 2
    DZ=$(walk)
    echo "  unsaddled: moved ${DZ} mm"
    [ "${DZ#-}" -le 500 ] || bad "an unsaddled horse obeyed: $DZ mm"
    xdotool key e
    wait_count "mount window slots=2 parts=3" 1 15 || bad "no horse window on the inventory key"
    sleep 1; shot window; xdotool key e; sleep 1
    say_server "item replace entity @e[type=horse,limit=1] horse.saddle with saddle"
    sleep 2
    DZ=$(walk)
    echo "  saddled: moved ${DZ} mm"
    [ "$DZ" -ge 3000 ] || bad "a saddled horse moved only $DZ mm"
    grep -q "ride corrected" "$W/run.out" && bad "the server corrected the vehicle"
else
    bad "no ride start"
fi
grep -E "mcplay: (ride|mount)" "$W/run.out" | head
finish
