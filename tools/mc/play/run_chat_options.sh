#!/usr/bin/env bash
# tools/mc/play/run_chat_options.sh -- the chat options against the official 1.20.1 server, once with defaults and once
# changed: chat text size, chat delay, text background everywhere, link prompt, hide matched names. The rules compared
# against are ChatComponent, ChatListener, Options.getBackgroundColor and ConfirmLinkScreen. SCREEN_NEG=1 leaves the
# options at their defaults in the second run; the gate then has to FAIL.
set -uo pipefail
GATE=mc-chat-options
. "$(dirname "${BASH_SOURCE[0]}")/screen_env.sh"
export MCPLAY_CHAT_LOG=1 MCPLAY_CONFIG="$W/m.cfg"
printf 'name=%s\nprotocol=763\n' "$NAME" > "$MCPLAY_CONFIG"
TALKER=""; TALKER_XV=""; STAMPER=""
trap 'kill $STAMPER $TALKER $TALKER_XV 2>/dev/null; cleanup' EXIT
# the browser of this gate only writes down what it was asked to open
mkdir -p "$W/bin"
printf '#!/bin/sh\necho "$1" >> "%s/opened.txt"\n' "$W" > "$W/bin/xdg-open"
chmod +x "$W/bin/xdg-open"
export PATH="$W/bin:$PATH"
URL=https://example.org/page

said() { if wait_log "$W/client.out" "$2" 30; then ok "$1"; else bad "$1"; fi; }
now_ms() { echo $(($(date +%s%N) / 1000000)); }

# stamp: the client's output with the time each line appeared, so that polling and screenshots do not blur the delays
stamp() {
    : > "$W/stamps"
    tail -n +1 -F "$W/client.out" > >(while read -r line; do echo "$(now_ms) $line"; done >> "$W/stamps") 2>/dev/null & STAMPER=$!
}

# seen_at TEXT: milliseconds at which the chat showed the line
seen_at() { wait_log "$W/stamps" "chat line=.*$1" 30 || { echo 0; return; }; grep -m1 "chat line=.*$1" "$W/stamps" | cut -d' ' -f1; }

# gap LABEL FIRST SECOND LOW HIGH
gap() {
    local ms=$(($3 - $2))
    if [ "$2" -gt 0 ] && [ "$3" -gt 0 ] && [ $ms -ge "$4" ] && [ $ms -le "$5" ]; then ok "$1 (${ms} ms)"; else bad "$1 (${ms} ms)"; fi
}

start_talker() {
    local dn; dn=$(bash tools/mc/pick_display.sh 200 40)
    Xvfb :$dn -screen 0 1024x600x24 >"$W/xvfb2.log" 2>&1 & TALKER_XV=$!
    bash tools/mc/wait_display.sh $dn
    DISPLAY=:$dn MCPLAY_AUDIO=0 MCPLAY_RUN_S=600 MCPLAY_VIEW=2 MCPLAY_FPS=10 MCPLAY_PROTOCOL=763 MCPLAY_CHAT_TEST=heard \
        MCPLAY_CONFIG="$W/talker.cfg" "${MCPLAY_BIN:-$W/mcplay}" 127.0.0.1 "$PORT" Talker > "$W/talker.out" 2>&1 & TALKER=$!
}

# hides Talker in Social Interactions
hide_talker() {
    click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
    key p
    said "$1: the social window opens" 'social screen open'
    sleep 1
    click_at $((WIN_W / 2 + 80 * GUI_S)) $((50 * GUI_S))
    said "$1: Talker is hidden" 'social hidden=true'
    key Escape
}

# click_link X Y: a fresh link line, the chat opened, the line clicked
click_link() {
    cmd "tellraw $NAME {\"text\":\"linklinklinklink\",\"clickEvent\":{\"action\":\"open_url\",\"value\":\"$URL\"}}"
    sleep 1
    key t; sleep 1
    click_at "$1" "$2"
    sleep 1
}

delayed_says() {
    local label=$1 first second third
    sleep 5
    stamp
    cmd "say ${label}one"; cmd "say ${label}two"; cmd "say ${label}three"
    first=$(seen_at "${label}one")
    sleep 0.5; shot "$label-queue"
    second=$(seen_at "${label}two")
    third=$(seen_at "${label}three")
    sleep 0.5; shot "$label-queue-gone"
    kill "$STAMPER"
    if [ "$label" = normal ]; then
        gap "no delay: the three lines arrive together" "$first" "$third" 0 2500
    else
        gap "chat delay 4 s: the second line waits" "$first" "$second" 3700 6000
        gap "chat delay 4 s: the third line waits again" "$second" "$third" 3700 6000
    fi
}

# run NAME LINK_X LINK_Y OPTION_LINE...
run() {
    local label=$1 lx=$2 ly=$3; shift 3
    printf '%s\n' version:3465 'renderClouds:"false"' "$@" > "$W/options.txt"
    rm -f "$W/opened.txt"
    start_client
    start_talker
    said "$label: the other player talks" 'chat line=<Talker> .*heard'
    cmd "tp $NAME 0.5 -60 0.5 0 0"
    hide_talker "$label"
    delayed_says "$label"
    cmd "tellraw $NAME {\"text\":\"<Talker> spoofed\"}"
    cmd "tellraw $NAME {\"text\":\"MMMMMMMMMMMMMMMMMMMM\",\"color\":\"yellow\"}"
    sleep 1; shot "$label-chat"
    cmd "scoreboard players set Alice board 5"
    cmd "title $NAME actionbar {\"text\":\"WWWWWWWW\"}"
    sleep 1; shot "$label-actionbar"
    click_link "$lx" "$ly"
    shot "$label-link"
    cp "$W/client.out" "$W/$label.out"
}

stop_clients() {
    kill "$CL_PID" "$XV_PID" "$TALKER" "$TALKER_XV" 2>/dev/null
    wait_log "$W/server.log" "$NAME left the game" 30
    wait_log "$W/server.log" "Talker left the game" 30
    sleep 2
    : > "$W/server.log.mark"
}

start_server
cmd "scoreboard objectives add board dummy"
cmd "scoreboard objectives setdisplay sidebar board"

run normal 28 392
grep -q 'chat line=<Talker> spoofed' "$W/normal.out" && bad "hide matched names: the spoofed line shows" || ok "hide matched names keeps the spoofed line out"
grep -q 'link prompt' "$W/normal.out" && ok "a link asks first" || bad "no link prompt"
[ -s "$W/opened.txt" ] && bad "the link opened without asking"
# Yes, the left one of the three buttons
click_at 217 292
sleep 1
grep -qx "$URL" "$W/opened.txt" 2>/dev/null && ok "Yes opens the link" || bad "Yes did not open the link"
stop_clients

changed=(chatScale:0.5 chatDelay:4.0 backgroundForChatOnly:false textBackgroundOpacity:1.0 chatLinksPrompt:false hideMatchedNames:false)
[ "${SCREEN_NEG:-0}" = 1 ] && changed=()
# the link line of the half size chat sits at half the distance from the left edge
run changed 14 396 "${changed[@]}"
grep -q 'chat line=<Talker> spoofed' "$W/changed.out" && ok "without hide matched names the line shows" || bad "the spoofed line is missing"
grep -q 'link prompt' "$W/changed.out" && bad "a prompt although it is switched off"
grep -qx "$URL" "$W/opened.txt" 2>/dev/null && ok "without the prompt the link opens at once" || bad "the link did not open at once"

python3 -I tools/mc/play/chat_options_check.py "$W" || ERR=1
finish
