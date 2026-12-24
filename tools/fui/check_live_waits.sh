#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_live_waits.sh [root] -- live tests wait for a condition, not for a time:
# Xvfb is started by xvfb.sh only, and no fixed sleep follows a program start.
root="${1:-$(dirname "$0")/../..}"
cd "$root" || exit 2
bad="$(awk '
    FNR == 1 { started = 0 }
    FILENAME !~ /(^|\/)xvfb\.sh$/ && /(^|[;&|] *)Xvfb +[-:"$]/ { print FILENAME ":" FNR ": " $0 }
    started && /^[[:space:]]*sleep +[1-9]/ { print FILENAME ":" FNR ": " $0 }
    !/^[[:space:]]*$/ { started = /(&|\$!)[[:space:]]*$/ && !/&&[[:space:]]*$/ }
' tools/fui/*.sh)"
if [ -n "$bad" ]; then
    echo "live waits: use start_xvfb (tools/fui/xvfb.sh) and wait for the window, not for a time:"
    echo "$bad"
    exit 1
fi
echo "live waits: OK"
