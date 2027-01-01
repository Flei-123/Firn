#!/usr/bin/env bash
# tools/mc/play/run_obfuscated_sign.sh [off] -- obfuscated sign text of the official 1.20.1 server must flicker: two pictures
# of the same still scene differ on the sign. `off` writes plain text (negative control, must fail with "stands still").
set -uo pipefail
GATE=mc-play-obfuscated-sign
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
OBFUSCATED=true
[ "$MODE" = off ] && OBFUSCATED=false

world_up
client_up 90
LINE="'{\"text\":\"MMMMMMMM\",\"obfuscated\":$OBFUSCATED}'"
cmd "setblock 0 -60 2 minecraft:oak_sign[rotation=8]{front_text:{messages:[$LINE,$LINE,$LINE,$LINE]}}"
cmd "tp WorldA 0.5 -60 0.5 0 35"
sleep 6
shot first
sleep 1
shot second
CHANGED=$(python3 -I -c 'import sys; from PIL import Image, ImageChops; a, b = (Image.open(p).convert("RGB").crop((220, 80, 420, 280)) for p in sys.argv[1:3]); print(sum(1 for p in ImageChops.difference(a, b).getdata() if sum(p) > 60))' "$W/first.png" "$W/second.png")
echo "  changed pixels on the sign: $CHANGED"
[ "$CHANGED" -gt 40 ] || bad "obfuscated text stands still"
finish
