#!/usr/bin/env bash
# tools/mc/play/run_screen_chatlines.sh -- chat lines as the official 1.20.1 client words them: /me, an advancement
# announcement and `say`, against the official server. Prints `RESULT mc-screen-chatlines`.
set -uo pipefail
GATE=mc-screen-chatlines
. "$(dirname "$0")/screen_env.sh"
export MCPLAY_CHAT_LOG=1
# the client types its own command once the world is there
[ "${SCREEN_NEG:-0}" = 1 ] || export MCPLAY_CHAT_TEST='/me waves' MCPLAY_CHAT_TEST_TICKS=300
said() { if wait_log "$W/client.out" "$2" 30; then ok "$1"; else bad "$1"; fi; }
start_server
start_client
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    cmd "advancement grant $NAME only minecraft:story/mine_stone"
    cmd "say hello"
fi
said "/me is worded as an emote" "mcplay: chat line=\* $NAME waves"
said "the advancement announcement is translated" "mcplay: chat line=$NAME has made the advancement \[Stone Age\]"
said "the console keeps its brackets" "mcplay: chat line=\[Server\] hello"
sleep 1
shot chat
finish
