#!/usr/bin/env bash
# tools/mc/play/run_item_icons.sh [off|gl|vk] -- chest, ender chest, shulker box, banner, heads and shield in the hotbar show
# their models, not the particle picture, and a banner held in the first person hand does too. `off` is the negative control (MCPLAY_BLOCK_MODELS=0) and must FAIL.
# Prints `RESULT mc-play-item-icons: ok|FAIL`.
set -uo pipefail
GATE=mc-play-item-icons
MODE=${1:-on}
. "$(dirname "$0")/world_env.sh"
[ "$MODE" = off ] && export MCPLAY_BLOCK_MODELS=0
[ "$MODE" = gl ] && export MCPLAY_GL=1
[ "$MODE" = vk ] && export MCPLAY_GFX=vk
world_up
client_up 45
for item in chest ender_chest red_shulker_box white_banner creeper_head player_head shield trapped_chest; do
    cmd "give WorldA minecraft:$item 1"
done
sleep 5
shot hotbar
python3 -I -c 'import sys; from PIL import Image; Image.open(sys.argv[1]).crop((225, 325, 415, 360)).resize((1140, 210), Image.NEAREST).save(sys.argv[2])' "$W/hotbar.png" "$W/hotbar_zoom.png"
# A posed model leaves the top corners of its slot empty, a flat particle picture fills them. The ninth slot is empty and
# gives the background.
BARE=$(python3 -I - "$W/hotbar.png" <<'PY'
import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
def empty_corner(slot, x):
    return all(abs(a - b) <= 24 for a, b in zip(im.getpixel((232 + 20 * slot + x, 341)), im.getpixel((392 + x, 341))))
print(sum(1 for slot in range(8) if empty_corner(slot, 0) and empty_corner(slot, 15)))
PY
)
echo "  model icons=$BARE of 8"
[ "$BARE" -eq 8 ] || bad "only $BARE of 8 items show a model icon"
# the banner's white cloth against its particle picture, oak planks
cmd "item replace entity WorldA weapon.mainhand with minecraft:white_banner"
sleep 3
shot held
CLOTH=$(python3 -I -c 'import sys; from PIL import Image; print(sum(1 for r, g, b in Image.open(sys.argv[1]).convert("RGB").crop((360, 120, 640, 315)).getdata() if min(r, g, b) > 100 and max(r, g, b) - min(r, g, b) < 24))' "$W/held.png")
echo "  held banner white=$CLOTH"
[ "$CLOTH" -gt 500 ] || bad "no banner model in the hand"
finish
