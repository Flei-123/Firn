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
VIEWER=BarViewer
boss_setup
$FIRNC -o "$W/mcplay" demos/mcplay/main.fi 2>"$W/err" || { head -10 "$W/err"; fail "demos/mcplay does not compile"; }
boss_start_firn
DN=$(bash tools/mc/pick_display.sh 90 100)
Xvfb :$DN -screen 0 1024x600x24 >"$W/xvfb.log" 2>&1 & XV_PID=$!
bash tools/mc/wait_display.sh $DN
export DISPLAY=:$DN
printf 'name=%s\nprotocol=763\nview=4\n' "$VIEWER" > "$W/p.cfg"
FIRN_AUDIO=null MCPLAY_AUDIO=0 MCPLAY_FPS=30 MCPLAY_W=854 MCPLAY_H=480 MCPLAY_LOG=- MCPLAY_CREATIVE=1 MCPLAY_CONFIG="$W/p.cfg" \
    MCPLAY_PROTOCOL=763 MCPLAY_RUN_S=150 "$W/mcplay" 127.0.0.1 "$FPORT" "$VIEWER" > "$W/client.out" 2>&1 &
CLIENT=$!
for i in $(seq 1 120); do grep -q "$VIEWER joined" "$W/firn/out.log" && break; sleep 1; done
sleep 12
WIN=$(xdotool search --name mcplay 2>/dev/null | head -1)
[ -n "$WIN" ] || { kill "$CLIENT" 2>/dev/null; fail "no window"; }
# the console has no /execute: an op bot (listed in ops.json) gives the commands
say() { node tools/mc/server/boss/bot_say.cjs 127.0.0.1 "$FPORT" "$1" >/dev/null 2>>"$W/say.err"; }
# look <name> <check mode>
look() {
    xwd -id "$WIN" -silent -out "$W/$1.xwd" && python3 -I tools/mc/menu/xwd_to_ppm.py "$W/$1.xwd" "$W/$1.ppm" &&
        python3 -I tools/mc/play/hud_check.py "$2" "$W/$1.ppm" "$MC_VANILLA_JAR" ||
        { [ -n "${BOSS_KEEP:-}" ] && mkdir -p "$BOSS_KEEP" && cp "$W/$1.ppm" "$BOSS_KEEP/"; return 1; }
}
# firnmc-server has no `execute at`: both go to a fixed spot above the terrain
say "tp $VIEWER 0.5 150 0.5"
say "summon minecraft:wither 0.5 150 6"
TRIES=20
# shows <name> <check mode>: waits for the bar (a loaded server is late), then reports
shows() {
    for i in $(seq 1 $TRIES); do look "$1" "$2" >/dev/null && break; sleep 2; done
    look "$1" "$2"
}
gone() {
    for i in $(seq 1 $TRIES); do look gone "$1" >/dev/null || return 0; sleep 2; done
    return 1
}
shows wither boss_purple || ERR=1
say "kill @e[type=wither]"
if gone boss_purple; then echo "  ok    the bar leaves with the wither"
else echo "  FAIL  the bar stayed after the wither died"; ERR=1; fi
say "execute in minecraft:the_end run tp $VIEWER 0 90 30"
shows dragon boss_pink || ERR=1
kill "$CLIENT" 2>/dev/null; wait "$CLIENT" 2>/dev/null
[ $ERR = 0 ] && echo "RESULT mc-bossbar: ok" || echo "RESULT mc-bossbar: FAIL"
exit $ERR
