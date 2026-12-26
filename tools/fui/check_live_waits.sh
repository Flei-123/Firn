#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_live_waits.sh [root] -- live tests wait for a condition, not for a time:
# Xvfb is started by xvfb.sh only, no fixed sleep follows a program start, the
# converted browser checks never pause before a picture, and no live test counts retries
# instead of waiting up to a deadline (counted_polls.awk).
root="${1:-$(dirname "$0")/../..}"
here="$(cd "$(dirname "$0")" && pwd)"
cd "$root" || exit 2
bad="$(awk '
    FNR == 1 { started = 0 }
    FILENAME !~ /(^|\/)xvfb\.sh$/ && /(^|[;&|] *)Xvfb +[-:"$]/ { print FILENAME ":" FNR ": " $0 }
    FILENAME !~ /(^|\/)check_live_waits\.sh$/ && !/^[[:space:]]*#/ && /xvfb-run +-/ { print FILENAME ":" FNR ": " $0 }
    started && /^[[:space:]]*sleep +[1-9]/ { print FILENAME ":" FNR ": " $0 }
    !/^[[:space:]]*$/ { started = /(&|\$!)[[:space:]]*$/ && !/&&[[:space:]]*$/ }
' tools/fui/*.sh)"
# The browser checks that have been moved to Browser.shot_when stay free of pauses.
for check in tools/wasm/editorcheck.py; do
    [ -f "$check" ] && bad="$bad$(grep -Hn 'time\.sleep' "$check")"
done
# These live tests pause through x11drv.settle; short polling steps and measurement windows stay.
for check in tools/dialog/*_live.py tools/fui/x11shm.py tools/fui/kitlive.py tools/fui/term_x11.py tools/fui/appwin_live.py; do
    [ -f "$check" ] || continue
    bad="$bad$(grep -HnE 'time\.sleep\(([^0]|0\.(2[5-9]|[3-9]))' "$check" | grep -v '# measurement window')"
    bad="$bad$(awk -f "$here/counted_polls.awk" "$check")"
done
# A fresh Wine prefix is created by wine_boot, outside the time limit of the program under test.
for script in tools/fui/*.sh; do
    grep -q '^export WINEPREFIX=' "$script" || continue
    grep -q '^wine_boot' "$script" || bad="$bad$script: exports a new WINEPREFIX without wine_boot"
done
if [ -n "$bad" ]; then
    echo "live waits: wait for the window or the picture (xvfb.sh, Browser.shot_when), not for a time:"
    echo "$bad"
    exit 1
fi
echo "live waits: OK"
