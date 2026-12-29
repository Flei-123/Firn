#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/themeweb.sh [shot-dir] -- the saved theme and the theme chooser on the web, live in headless Chromium.
set -uo pipefail
cd "$(dirname "$0")/../.."
ROOT=$(pwd)
export FIRNLIB="$ROOT/lib"
FIRNC=${FIRNC:-$ROOT/compiler/target/release/firnc}
. "$ROOT/tools/wasm/weblib.sh"
SITE=$(mktemp -d "${TMPDIR:-/tmp}/themeweb.XXXXXX")
trap 'rm -rf "$SITE"' EXIT
web_site_prepare "$SITE" ""
web_compile "$SITE/themeweb.wasm" dev tools/fui/themeapply_main.fi || exit 1
web_page_write "$SITE/themeweb.html" "Theme follower" themeweb.wasm
SHOTS=${1:-}
[ -z "$SHOTS" ] || mkdir -p "$SHOTS"
STATUS=0
python3 tools/fui/themeweb_live.py "$SITE" $SHOTS || STATUS=1
web_site_prepare "$SITE" examples/fui_apps/data
web_compile "$SITE/settings.wasm" release-safe examples/fui_apps/settings/main.fi || exit 1
web_page_write "$SITE/settings.html" "Settings" settings.wasm
python3 -I tools/fui/themepick_web_live.py "$SITE" $SHOTS || STATUS=1
exit $STATUS
