#!/usr/bin/env bash
# tools/mc/play/run_screen_f3.sh -- F3 combinations against the official 1.20.1 server; the server's playerGameType is the check
# for F3+N and F3+F4. Prints `RESULT mc-screen-f3`.
set -uo pipefail
GATE=mc-screen-f3
. "$(dirname "$0")/screen_env.sh"
said() { if wait_log "$W/client.out" "$2" 20; then ok "$1"; else bad "$1"; fi; }
# combo KEY: press KEY while F3 is held
combo() { xdotool keydown F3; sleep 0.4; xdotool key "$1"; sleep 0.6; xdotool keyup F3; sleep 0.6; }
start_server
start_client
cmd "op $NAME"
click_at $((WIN_W / 2)) $((WIN_H / 2)) 1
# the first combination must not race the world coming up
sleep 5
# F1: the hotbar and the hand in the lower part of the picture give way to the flat grass
shot shown
[ "${SCREEN_NEG:-0}" = 1 ] || key F1
sleep 1; shot hidden
if python3 -I -c 'import sys; from PIL import Image
def grass(path, box):
    raw = Image.open(path).convert("RGB").crop(box).tobytes()
    px = [raw[i:i + 3] for i in range(0, len(raw), 3)]
    return sum(1 for r, g, b in px if g > r and g > b) / len(px)
hotbar, hand = (250, 440, 600, 475), (620, 370, 760, 478)
sys.exit(0 if all(grass(sys.argv[1], a) < 0.85 and grass(sys.argv[2], a) > 0.95 for a in (hotbar, hand)) else 1)' "$W/shown.png" "$W/hidden.png"; then
    ok "F1 hides the hotbar and the hand"
else
    bad "F1 did not hide the hotbar and the hand"
fi
[ "${SCREEN_NEG:-0}" = 1 ] || key F1
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    combo q
    said "F3+Q lists the combinations" "mcplay: f3 message F3 + D = Clear chat"
    sleep 1; shot help
    combo d
    said "F3+D empties the chat" "mcplay: f3 chat cleared lines=0"
    combo c
    said "F3+C copies a command with the position" "mcplay: f3 clipboard /execute in minecraft:overworld run tp @s -\?[0-9]*\.[0-9][0-9] "
    combo p
    said "F3+P switches the focus pause off" "mcplay: f3 message \[Debug\]: Pause on lost focus: disabled"
    combo n
fi
server_data "F3+N switches to spectator" "data get entity $NAME playerGameType" '3$'
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    combo n
fi
server_data "F3+N switches back" "data get entity $NAME playerGameType" '0$'
if [ "${SCREEN_NEG:-0}" != 1 ]; then
    xdotool keydown F3; sleep 0.4; xdotool key F4; sleep 0.6; xdotool key F4; sleep 0.6; shot switcher; xdotool keyup F3; sleep 0.8
fi
# the first F4 opens on the current mode, the second press moves one on
server_data "F3+F4 picks the next mode" "data get entity $NAME playerGameType" '1$'
finish
