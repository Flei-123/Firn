#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# Ridgeline (examples/fui_apps/ridgeline): desktop, phone and phone trail page, light and dark,
# against tools/fui/golden/ridgeline. `--update` rewrites the goldens after an intended change.
set -e
cd "$(dirname "$0")/../.."
export FIRNLIB="$(pwd)/lib"
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
MAX="${RIDGELINE_GOLDEN_MAX:-0.5}"
MODE=compare
[ "$1" = "--update" ] && MODE=update
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
mkdir -p "$T/img"
"$FIRNC" --opt-level=release-safe -o "$T/ridgeline" examples/fui_apps/ridgeline/main.fi
for theme in light dark; do
    "$T/ridgeline" --theme "$theme" --size 1280x800 --shot "$T/img/desktop-$theme.png" > /dev/null
    "$T/ridgeline" --theme "$theme" --size 390x844 --shot "$T/img/phone-$theme.png" > /dev/null
    "$T/ridgeline" --theme "$theme" --size 390x844 --open --shot "$T/img/phone_trail-$theme.png" > /dev/null
done
python3 -I tools/fui/designlint.py examples/fui_apps/ridgeline
if [ "$MODE" = update ]; then
    python3 -I tools/fui/refdiff.py update "$T/img" tools/fui/golden/ridgeline
else
    python3 -I tools/fui/refdiff.py compare "$T/img" tools/fui/golden/ridgeline --max "$MAX"
fi
