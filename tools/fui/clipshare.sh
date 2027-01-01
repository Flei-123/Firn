#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/clipshare.sh -- copy and paste of fui.app fields BETWEEN programs (two real windows and xclip, private Xvfb).
#   FIRNC=... sh tools/fui/clipshare.sh
# Exit 0 = every check passed; 77 = the prerequisites are missing (Xvfb, xdotool, xclip, python3).
set -u
cd "$(dirname "$0")/../.." || exit 2
FIRNC="${FIRNC:-firnc}"
for tool in Xvfb xdotool xclip python3; do
    command -v "$tool" >/dev/null 2>&1 || { echo "clipshare: $tool missing -- not testable"; exit 77; }
done
D="$(mktemp -d)"
trap 'rm -rf "$D"' EXIT
FIRNLIB="$PWD/lib" "$FIRNC" --opt-level=dev -o "$D/clipshare" tools/fui/clipshare/main.fi || { echo "clipshare: build failed"; exit 1; }
# the gate is about the system clipboard: a program must not find one through helper programs of the host
env -u WAYLAND_DISPLAY FIRN_CLIPBOARD=native python3 -I tools/fui/clipshare/drive.py "$D/clipshare" "$D"
