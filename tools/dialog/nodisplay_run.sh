#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/dialog/nodisplay_run.sh -- without DISPLAY lib/window must report "no window" and must not
# touch any X server (it used to connect to display 0, which belongs to the logged-in user).
set -e
cd "$(dirname "$0")/../.."
export FIRNLIB="$(pwd)/lib"
FIRNC="${FIRNC:-$(pwd)/compiler/target/release/firnc}"
W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT
"$FIRNC" --opt-level=dev -o "$W/nodisplay" tools/dialog/nodisplay_main.fi
if command -v strace >/dev/null 2>&1; then
    env -u DISPLAY strace -f -o "$W/trace" -e trace=connect "$W/nodisplay"
    if grep -q 'X11-unix' "$W/trace"; then
        echo "FAIL: tried to connect to an X server without DISPLAY"
        exit 1
    fi
else
    env -u DISPLAY "$W/nodisplay"
fi
DISPLAY='' "$W/nodisplay"
echo "NODISPLAY PASSED"
