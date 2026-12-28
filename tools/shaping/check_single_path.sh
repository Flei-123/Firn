#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/shaping/check_single_path.sh -- text is shaped one way, fui.runshape. Red when the old entry point comes
# back or something shapes past the run shaper.
set -uo pipefail
cd "$(dirname "$0")/../.."
bad=0
old=$(grep -rnwE "shape_run" --include=*.fi lib tools examples 2>/dev/null)
if [ -n "$old" ] || [ -e lib/fui/shape.fi ]; then
    echo "  FAIL the old shaping entry point is back"
    echo "$old" | head -5
    bad=1
fi
past=$(grep -rnE "^import fui\.shaping\." --include=*.fi lib tools examples 2>/dev/null |
    grep -vE "^(lib/fui/runshape\.fi|lib/fui/shaping/|tools/fui/gsubctx_main\.fi)")
if [ -n "$past" ]; then
    echo "  FAIL fui.shaping is internal to fui.runshape"
    echo "$past" | head -5
    bad=1
fi
[ $bad -eq 0 ] && echo "  ok one shaping path (fui.runshape)"
exit $bad
