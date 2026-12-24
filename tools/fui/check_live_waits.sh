#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_live_waits.sh [root] -- live tests wait for a condition, not for a time:
# Xvfb is started by xvfb.sh only, no fixed sleep follows a program start, and the
# converted browser checks never pause before a picture.
root="${1:-$(dirname "$0")/../..}"
cd "$root" || exit 2
bad="$(awk '
    FNR == 1 { started = 0 }
    FILENAME !~ /(^|\/)xvfb\.sh$/ && /(^|[;&|] *)Xvfb +[-:"$]/ { print FILENAME ":" FNR ": " $0 }
    started && /^[[:space:]]*sleep +[1-9]/ { print FILENAME ":" FNR ": " $0 }
    !/^[[:space:]]*$/ { started = /(&|\$!)[[:space:]]*$/ && !/&&[[:space:]]*$/ }
' tools/fui/*.sh)"
# The browser checks that have been moved to Browser.shot_when stay free of pauses.
for check in tools/wasm/editorcheck.py; do
    [ -f "$check" ] && bad="$bad$(grep -Hn 'time\.sleep' "$check")"
done
# The dialog live tests pause through x11drv.settle; only short polling steps stay.
for check in tools/dialog/*_live.py tools/fui/x11shm.py; do
    [ -f "$check" ] && bad="$bad$(grep -HnE 'time\.sleep\(([^0]|0\.(2[5-9]|[3-9]))' "$check")"
done
if [ -n "$bad" ]; then
    echo "live waits: wait for the window or the picture (xvfb.sh, Browser.shot_when), not for a time:"
    echo "$bad"
    exit 1
fi
echo "live waits: OK"
