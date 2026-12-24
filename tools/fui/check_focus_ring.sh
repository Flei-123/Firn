#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_focus_ring.sh [root] -- the focus ring adds its own reach (render.focus_ring_reach):
# a caller that grows the body first draws a second ring distance next to the shared one.
root="${1:-$(dirname "$0")/../..}"
cd "$root" || exit 2
bad="$(grep -rnE --include='*.fi' 'focus_ring(_around)?\(c, [^,]* - (kit\.)?ln\(' lib examples 2>/dev/null)"
if [ -n "$bad" ]; then
    echo "focus ring: pass the body, not a grown box:"
    echo "$bad"
    exit 1
fi
echo "focus ring: OK"
