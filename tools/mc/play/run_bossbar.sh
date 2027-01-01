#!/usr/bin/env bash
# tools/mc/play/run_bossbar.sh -- the boss bars of firnmc-server as mcplay draws them (Xvfb, needs the 1.20.1 client jar for
#   the bar sprites): purple over a summoned wither, gone with it, pink in the End. Prints `RESULT mc-bossbar: ok`.
set -uo pipefail
cd "$(dirname "$0")/../../.."
export MC_VANILLA_JAR=${MC_VANILLA_JAR:-/root/.w5/jars/client-1.20.1.jar}
export MC_VANILLA_ASSETS=${MC_VANILLA_ASSETS:-/root/.w5/menu-assets}
export MC_VANILLA_INDEX=${MC_VANILLA_INDEX:-5}
export MC_VANILLA=1
. tools/mc/server/boss/boss_pair.sh
XV_PID=""; ERR=0
trap '[ -n "$XV_PID" ] && kill "$XV_PID" 2>/dev/null; boss_cleanup' EXIT
fail() { echo "  FAIL  $1"; echo "RESULT mc-bossbar: FAIL"; exit 1; }
[ -f "$MC_VANILLA_JAR" ] || fail "missing $MC_VANILLA_JAR"
boss_setup
$FIRNC -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
boss_start_firn
DN=$(bash tools/mc/pick_display.sh 90 100)
Xvfb :$DN -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
bash tools/mc/wait_display.sh $DN
export DISPLAY=:$DN
printf 'name=%s\nprotocol=763\nview=4\n' "$BOT_NAME" > "$W/p.cfg"
FIRN_AUDIO=null MCPLAY_AUDIO=0 MCPLAY_FPS=30 MCPLAY_W=854 MCPLAY_H=480 MCPLAY_LOG=- MCPLAY_CREATIVE=1 MCPLAY_CONFIG="$W/p.cfg" \
    MCPLAY_PROTOCOL=763 MCPLAY_RUN_S=150 "$W/mcplay" 127.0.0.1 "$FPORT" "$BOT_NAME" > "$W/client.out" 2>&1 &
CLIENT=$!
for i in $(seq 1 120); do grep -q "$BOT_NAME joined" "$W/firn/out.log" && break; sleep 1; done
sleep 12
WIN=$(xdotool search --name mcplay 2>/dev/null | head -1)
[ -n "$WIN" ] || { kill "$CLIENT" 2>/dev/null; fail "no window"; }
# look <name> <check mode>
look() {
    xwd -id "$WIN" -silent -out "$W/$1.xwd" && python3 -I tools/mc/menu/xwd_to_ppm.py "$W/$1.xwd" "$W/$1.ppm" &&
        python3 -I tools/mc/play/hud_check.py "$2" "$W/$1.ppm" "$MC_VANILLA_JAR"
}
echo "execute at $BOT_NAME run summon minecraft:wither ~ ~12 ~6" >&4
sleep 5
look wither boss_purple || ERR=1
echo "kill @e[type=wither]" >&4
sleep 4
if look gone boss_purple >/dev/null; then echo "  FAIL  the bar stayed after the wither died"; ERR=1
else echo "  ok    the bar leaves with the wither"; fi
echo "execute in minecraft:the_end run tp $BOT_NAME 0 90 30" >&4
sleep 25
look dragon boss_pink || ERR=1
kill "$CLIENT" 2>/dev/null; wait "$CLIENT" 2>/dev/null
[ $ERR = 0 ] && echo "RESULT mc-bossbar: ok" || echo "RESULT mc-bossbar: FAIL"
exit $ERR
