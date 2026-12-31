#!/usr/bin/env bash
# tools/mc/play/run_move_effects.sh -- Levitation and Slow Falling against the official 1.20.1 server: the player rises
# and sinks the way the server expects (it logs "moved too quickly/wrongly" otherwise). Start it via heavy.
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-move-effects
. tools/mc/play/move_env.sh
build_mcplay
start_server survival
start_display
start_client PLev 45
sleep 8
say_server "tp PLev 0.5 -60 0.5 0 0"
sleep 3
height() { local n; n=$(wc -l < "$W/server.log"); say_server "data get entity PLev Pos"; sleep 1; tail -n +"$n" "$W/server.log" | grep "entity data" | tail -1 | sed 's/.*entity data: //' | tr -d '[]d ' | cut -d, -f2; }
check() { python3 -I -c "import sys; y=float(sys.argv[1] or 'nan'); sys.exit(0 if $2 else 1)" "$1"; }

say_server "effect give PLev minecraft:levitation 4 1"
sleep 4
Y=$(height)
echo "  after 4 s of levitation II: y=$Y"
check "$Y" "-55 < y < -50" || bad "no levitation (y=$Y)"
say_server "effect give PLev minecraft:slow_falling 60 0"
say_server "tp PLev 0.5 -30 0.5"
sleep 4
Y=$(height)
echo "  4 s of slow falling from -30: y=$Y"
# 0.49 blocks per tick at most: well above the ground a normal fall reaches within 2 s
check "$Y" "-60 < y < -33" || bad "no slow falling (y=$Y)"
wait $MC_PID; MC_PID=""
finish
