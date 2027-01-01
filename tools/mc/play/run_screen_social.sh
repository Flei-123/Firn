#!/usr/bin/env bash
# tools/mc/play/run_screen_social.sh -- Social Interactions against the official 1.20.1 server: a second client talks, the first one
# hides that player in the window and no longer sees the next message. SCREEN_NEG=1 leaves out the button, the gate has to FAIL.
set -uo pipefail
GATE=mc-screen-social
. "$(dirname "$0")/screen_env.sh"
said() { if wait_log "$2" "$3" 30; then ok "$1"; else bad "$1"; fi; }
TALKER_XV=""; TALKER=""
trap 'kill $TALKER $TALKER_XV 2>/dev/null; cleanup' EXIT

start_server
export MCPLAY_CHAT_LOG=1
start_client
SCREEN_DISPLAY=$DISPLAY; SCREEN_WIN=$WIN
dn=$(bash tools/mc/pick_display.sh 200 40)
Xvfb :$dn -screen 0 1024x600x24 >"$W/xvfb2.log" 2>&1 & TALKER_XV=$!
bash tools/mc/wait_display.sh $dn
# talk MESSAGE: (re)join as Talker, who says MESSAGE by itself once in the world. A restart keeps the account, so it stays hidden.
talk() {
    if [ -n "$TALKER" ]; then
        kill "$TALKER"; wait "$TALKER" 2>/dev/null
        wait_log "$W/server.log" 'Talker left the game' 60 || fail "the second client did not leave"
    fi
    DISPLAY=:$dn MCPLAY_AUDIO=0 MCPLAY_RUN_S=600 MCPLAY_VIEW=2 MCPLAY_FPS=20 MCPLAY_PROTOCOL=763 MCPLAY_CHAT_TEST="$1" \
        "${MCPLAY_BIN:-$W/mcplay}" 127.0.0.1 "$PORT" Talker > "$W/talker.out" 2>&1 & TALKER=$!
    wait_log "$W/server.log" "<Talker> $1" 120 || { tail -5 "$W/talker.out"; fail "the second client did not talk"; }
}

talk heard
said "a message of the other player arrives" "$W/client.out" 'chat line=<Talker> .*heard'
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
key p
said "the window opens" "$W/client.out" 'social screen open'
sleep 1
shot social
[ "${SCREEN_NEG:-0}" = 1 ] || click_at $(( WIN_W / 2 + 80 * GUI_S )) $(( 50 * GUI_S ))
sleep 1
shot social_hidden
key Escape
talk silenced
sleep 3
if grep -q 'chat line=<Talker> .*silenced' "$W/client.out"; then bad "the hidden player's message still shows"; else ok "the hidden player's message does not show"; fi
finish
