#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/glass_golden.sh [--update] -- glass on the surfaces (title bar, tooltip, dialog; levels 0 to 2) and on any box
# (backdrop-filter, lay.glass; with and without transparency) against tools/fui/golden/glass. `--update` after an intended change.
set -e
cd "$(dirname "$0")/../.."
export FIRNLIB="$(pwd)/lib"
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
MODE=compare
[ "$1" = "--update" ] && MODE=update
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
mkdir "$T/img"
"$FIRNC" --opt-level=dev -o "$T/glasspane" tools/fui/glasspane_main.fi
"$FIRNC" --opt-level=dev -o "$T/boxglass" tools/fui/boxglass_main.fi
"$T/glasspane" shot "$T/img" > /dev/null
"$T/boxglass" shot "$T/img/box.png" > /dev/null
"$T/boxglass" shot "$T/img/box-opaque.png" opaque > /dev/null
if [ "$MODE" = update ]; then
    python3 -I tools/fui/refdiff.py update "$T/img" tools/fui/golden/glass
else
    python3 -I tools/fui/refdiff.py compare "$T/img" tools/fui/golden/glass --max "${GLASS_GOLDEN_MAX:-0.5}"
fi
