#!/usr/bin/env bash
# Regenerates the store example's screenshots from the example apps (half size, committed under examples/fui_apps/data).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../../.." && pwd)
. "$ROOT/tools/testkit/firnc.sh"
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
export FIRNLIB=$ROOT/lib
cd "$ROOT"

shot() { # picture app width height args...
    local picture=$1 app=$2 w=$3 h=$4
    shift 4
    [ -x "$D/$app" ] || "$FIRNC" --opt-level=dev -o "$D/$app" "examples/fui_apps/$app/main.fi"
    "$D/$app" --theme light --size "${w}x$h" "$@" --shot "$D/full.png" >/dev/null
    python3 -I -c 'import sys
from PIL import Image
im = Image.open(sys.argv[1]).convert("RGB")
im.resize((im.width // 2, im.height // 2), Image.LANCZOS).save(sys.argv[2], optimize=True)' \
        "$D/full.png" "examples/fui_apps/data/$picture"
}

shot store-notes.png notes 1000 500
shot store-editor.png editor 1000 500
shot store-chat.png chat 1000 500
shot store-files.png tpl_files 1000 500
shot store-files-grid.png tpl_files 1000 500 --grid 1
shot store-settings-phone.png tpl_settings 390 780
