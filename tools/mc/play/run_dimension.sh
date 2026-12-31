#!/usr/bin/env bash
# tools/mc/play/run_dimension.sh -- mcplay against the official 1.20.1 server: through a real nether portal and back, then into the
# End. Checks dimension height, loading screen end, red Nether sky, standing player (no fall through a stale world).
# Negative control: MCPLAY_DIM_KEEP=1 must give "FAIL  no nether dimension". Start it via heavy (java server).
set -uo pipefail
cd "$(dirname "$0")/../../.."
GATE=mc-play-dimension
. tools/mc/play/move_env.sh
build_mcplay
start_server creative
start_display
start_client PDim 150 ${DIM_CLIENT_ENV:-}
sleep 4
pos_of() { local n; n=$(wc -l < "$W/server.log"); say_server "data get entity PDim Pos"; sleep 2; tail -n +"$n" "$W/server.log" | grep -oE "\[-?[0-9.]+d, -?[0-9.]+d, -?[0-9.]+d\]" | tail -1 | tr -d '[]d,'; }
count() { grep -cE "$1" "$W/run.out" 2>/dev/null; }
wait_count() { local i; for i in $(seq 1 "$3"); do [ "$(count "$1")" -ge "$2" ] && return 0; sleep 1; done; return 1; }
# platform + lit portal at y=150
say_server "fill -4 149 -4 9 149 4 stone"
say_server "fill 2 149 0 5 153 0 obsidian"
say_server "fill 3 150 0 4 152 0 nether_portal"
say_server "tp PDim 0.5 150 3.5"
sleep 4; shot overworld
say_server "tp PDim 3.5 150 0.5"
if wait_count "dimension kind=1 min_y=0 height=256" 1 40; then
    wait_count "dimension loaded" 1 40 || bad "nether never finished loading"
    sleep 6; shot nether
    NP=$(pos_of); echo "  nether position: $NP"
    read -r NX NY NZ <<< "$NP"
    # out of the arrival portal (creative takes it again after 1 tick otherwise), then back in
    say_server "execute in minecraft:the_nether run fill ${NX%.*} $(( ${NY%.*} - 1 )) $(( ${NZ%.*} + 3 )) ${NX%.*} $(( ${NY%.*} - 1 )) $(( ${NZ%.*} + 5 )) stone"
    say_server "execute in minecraft:the_nether run tp PDim $NX $NY $(( ${NZ%.*} + 4 )).5"
    sleep 5
    say_server "execute in minecraft:the_nether run tp PDim $NX $NY $NZ"
    if wait_count "dimension kind=0 min_y=-64 height=384" 1 40; then
        wait_count "dimension loaded" 2 40 || bad "overworld never finished loading"
        sleep 4; shot back
        say_server "execute in minecraft:the_end run tp PDim 100.5 49 0.5"
        if wait_count "dimension kind=2 min_y=0 height=256" 1 40; then
            wait_count "dimension loaded" 3 40 || bad "the End never finished loading"
            sleep 6; shot end
        else
            bad "no end dimension reported"
        fi
    else
        bad "no way back to the overworld"
    fi
else
    bad "no nether dimension reported"
fi
grep -E "mcplay: dimension" "$W/run.out"
grep -q "timeout=true" "$W/run.out" && bad "loading screen ran into its timeout"
grep poslog "$W/run.out" | tail -2
LAST=$(grep "poslog tick" "$W/run.out" | tail -1)
[ $ERR -ne 0 ] || case "$LAST" in *ground=true*) ;; *) bad "player not on the ground at the end: $LAST" ;; esac
if [ -f "$W/nether.png" ]; then
    python3 -I - "$W/nether.png" <<'PY' || bad "the Nether picture is not reddish (sky/fog of the old dimension?)"
import sys
from PIL import Image
px = list(Image.open(sys.argv[1]).convert("RGB").crop((0, 0, 640, 180)).getdata())
r, g, b = (sum(p[i] for p in px) / len(px) for i in range(3))
print("  nether upper half rgb = %.0f %.0f %.0f" % (r, g, b))
sys.exit(0 if r > b * 1.3 else 1)
PY
fi
finish
