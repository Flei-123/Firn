#!/bin/bash
# SPDX-License-Identifier: MPL-2.0
# FUI_WEBVIEW_CERTUS=<Certus tree> bash certus.sh <out-binary>
# Builds the demo with the Certus Glass backend. Library roots: the Certus tree's own composition
# (tools/work/mkflib.sh, target/flib2) with fui and plat replaced by this checkout.
# DOES NOT BUILD today (Certus pin 0.1.5342): Certus' forks of window, paint.canvas and font.* share the import paths
# of the Firn modules fui.app needs and lack part of their API (docs/fui-webview.md section 7).
set -eu
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
CERTUS="${FUI_WEBVIEW_CERTUS:?set FUI_WEBVIEW_CERTUS to a Certus tree}"
OUT="${1:?usage: certus.sh <out-binary>}"
FIRNC="${FIRNC:-$CERTUS/tools/firnc}"
[ -e "$CERTUS/lib/embed/webview_fui.fi" ] || { echo "no lib/embed/webview_fui.fi in $CERTUS" >&2; exit 1; }
# mkflib wants an absolute tree path: it builds its symlinks from it
CERTUS="$(cd "$CERTUS" && pwd)"
bash "$CERTUS/tools/work/mkflib.sh" "$CERTUS" >/dev/null
D="$(mktemp -d)"; trap 'rm -rf "$D"' EXIT
mkdir -p "$D/lib" "$D/app"
for l in "$CERTUS"/target/flib2/*; do ln -s "$(readlink -f "$l")" "$D/lib/$(basename "$l")"; done
rm -f "$D/lib/fui" "$D/lib/plat"
ln -s "$REPO/lib/fui" "$D/lib/fui"
ln -s "$REPO/lib/plat" "$D/lib/plat"
# Certus picks its window overlay (window.tabwin) by the folder of the entry file
ln -s "$CERTUS/lib/browser/window" "$D/app/window"
cp "$HERE/main.fi" "$D/app/main.fi"
cp "$HERE/demoview_certus.fi" "$D/app/demoview.fi"
FIRNLIB="$D/lib" "$FIRNC" --opt-level="${LEVEL:-release-fast}" -o "$OUT" "$D/app/main.fi"
