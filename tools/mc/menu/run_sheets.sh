#!/usr/bin/env bash
# tools/mc/menu/run_sheets.sh -- the menus drawn with a 26.3 client jar (one file per sprite) look like those drawn with the
# 1.20.1 jar (sheets): pause menu and options equal in every pixel, language and accessibility button of the title up to
# the grain of their frame.
# Negative control: a 26.3 jar without the button sprites must not give a menu.
cd "$(dirname "${BASH_SOURCE[0]}")/../../.."
. tools/testkit/firnc.sh
set -uo pipefail
export FIRNLIB="$(pwd)/lib"
W=$(mktemp -d); trap 'rm -rf "$W"' EXIT
fail() { echo "  FAIL  $1"; echo "RESULT mc-sheets: FAIL"; exit 1; }
export MCCLIENT_JAR_CACHE=${MCCLIENT_JAR_CACHE:-/root/.w5/jars}
for v in 1.20.1 26.3; do bash tools/mcclient/fetch_client.sh "$W/$v" $v >/dev/null || fail "client jar $v"; done
"$FIRNC" -o "$W/dump" tools/mc/menu/menu_dump.fi 2>"$W/err" || { head -5 "$W/err"; fail "menu_dump does not compile"; }

# exit 3 = drawn without a panorama, which is not part of the jar
draw() { MC_VANILLA_JAR=$1 MC_VANILLA_VERSION=$2 MC_VANILLA_ASSETS="$W/none" MENU_DUMP_SCREEN=$3 MENU_DUMP_OUT=$4 "$W/dump"; local rc=$?; [ $rc -eq 0 ] || [ $rc -eq 3 ]; }
for s in pause options title; do
  for v in 1.20.1 26.3; do draw "$W/$v/client.jar" $v $s "$W/$s-$v.ppm" || fail "$s is not drawn with $v"; done
done
python3 -I - "$W" <<'PY' || fail "the menus differ"
import sys
from PIL import Image, ImageChops
folder, bad = sys.argv[1], 0
# 854x480, GUI scale 2: screen, area, allowed difference per channel. 26.3 words two option buttons differently (left out).
AREAS = {
    "pause": [(0, 0, 854, 480, 0)],
    "options": [(0, 0, 854, 205, 0), (0, 205, 436, 285, 0), (0, 285, 854, 480, 0)],
    "title": [(178, 384, 218, 424, 40), (634, 384, 674, 424, 40)],
}
for screen, areas in AREAS.items():
    old, new = (Image.open(f"{folder}/{screen}-{v}.ppm").convert("RGB") for v in ("1.20.1", "26.3"))
    for *area, allowed in areas:
        difference = ImageChops.difference(old.crop(area), new.crop(area))
        most = max(high for _, high in difference.getextrema())
        print(f"  {'ok   ' if most <= allowed else 'FAIL '} {screen} {area}: difference {most}, allowed {allowed}")
        bad += most > allowed
sys.exit(bad > 0)
PY
cp "$W/26.3/client.jar" "$W/bare.jar"; zip -qd "$W/bare.jar" 'assets/minecraft/textures/gui/sprites/widget/*' 'assets/minecraft/textures/gui/sprites/hud/hotbar*' 'assets/minecraft/textures/gui/sprites/*' || fail "cannot strip the jar"
draw "$W/bare.jar" 26.3 pause "$W/bare.ppm" 2>/dev/null && fail "negative control: a menu without sprites"
echo "RESULT mc-sheets: ok"
