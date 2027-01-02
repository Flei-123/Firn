#!/usr/bin/env bash
# tools/mc/play/run_f3_debug.sh -- F3+A/B/G/H/I against the real 1.20.1 server: hitboxes and chunk borders show in the
# picture, advanced tooltips add lines, and the command F3+I copies describes the server's block exactly.
# SCREEN_NEG=1 presses the keys without F3; the gate then has to FAIL.
GATE=mc-f3-debug
. "$(dirname "${BASH_SOURCE[0]}")/screen_env.sh"
export MCPLAY_CONFIG="$W/m.cfg"
printf 'name=%s\nprotocol=763\n' "$NAME" > "$MCPLAY_CONFIG"
printf 'version:3465\nrenderClouds:"false"\n' > "$W/options.txt"
C="$W/client.out"
# combo KEY: KEY while F3 is held
combo() {
    if [ "${SCREEN_NEG:-0}" = 1 ]; then key "$1"; return; fi
    xdotool keydown F3; sleep 0.3; xdotool key "$1"; sleep 0.3; xdotool keyup F3; sleep 0.8
}
expect() { if wait_log "$C" "$2" "${3:-10}"; then ok "$1"; else bad "$1"; fi; }

start_server
start_client
cmd "gamerule sendCommandFeedback true"
cmd "item replace entity $NAME hotbar.0 with minecraft:diamond_sword{Damage:10}"
cmd "summon minecraft:armor_stand 0.5 -60 4.5 {NoGravity:1b}"
cmd "tp $NAME 0.5 -60 0.5 0 5"
sleep 4
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
shot plain
combo b
expect "F3+B finds the armour stand" 'mcplay: f3 hitboxes entities=[1-9]'
sleep 1.5
shot hitboxes
combo b
expect "F3+B hides the hitboxes again" 'Hitboxes: hidden'
combo g
expect "F3+G shows the chunk borders" 'Chunk borders: shown'
sleep 1.5
shot borders
combo g
expect "F3+G hides the chunk borders again" 'Chunk borders: hidden'

# the inventory tooltip of the damaged sword, before and after F3+H
hover() { key e; sleep 0.8; xdotool mousemove --window "$WIN" $(( (WIN_W - 176 * GUI_S) / 2 + 16 * GUI_S )) $(( (WIN_H - 166 * GUI_S) / 2 + 150 * GUI_S )); sleep 0.8; shot "$1"; key e; sleep 0.5; }
hover tooltip-plain
combo h
expect "F3+H is confirmed in chat" 'Advanced tooltips: shown'
hover tooltip-advanced
if grep -q '^advancedItemTooltips:true' "$W/options.txt"; then ok "F3+H is saved in options.txt"; else bad "F3+H is not saved"; fi

combo a
expect "F3+A reloads the chunks" 'Reloading all chunks'
sleep 3
shot reloaded

cmd "tp $NAME 0.5 -60 0.5 0 60"
sleep 2
combo i
expect "F3+I copies the block" 'mcplay: f3 clipboard /setblock '
command=$(grep -o 'f3 clipboard /setblock .*' "$C" | tail -1 | sed 's|.*clipboard /||')
before=$(wc -l < "$W/server.log")
cmd "$command"; sleep 1
# vanilla refuses to set a block that is there already, state for state
if tail -n +$((before + 1)) "$W/server.log" | grep -q 'Could not set the block'; then ok "the copied command is the server's block ($command)"
else bad "the copied command does not match ($command)"; fi

python3 -I tools/mc/play/f3_debug_check.py "$W" || ERR=1
finish
