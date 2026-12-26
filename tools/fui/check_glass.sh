#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_glass.sh [root] -- glass has one way: a box asks for it (backdrop-filter, lay.glass) or a surface calls
# glasspane.open/close/pane. A second one brings back what was removed with the fixed slots: its own cache, its own answer to
# "transparency is off", stale pixels after a partial repaint.
root="${1:-$(dirname "$0")/../..}"
cd "$root" || exit 2
bad=""

# findings <what> <pattern> <paths...>: the lines of lib and examples that match, without the files that own the subject
findings() {
    what="$1" pattern="$2" owners="$3"
    hits="$(grep -rnE --include='*.fi' "$pattern" lib/fui examples 2>/dev/null | grep -vE "^($owners)")"
    [ -z "$hits" ] || bad="$bad$what
$hits
"
}

findings "the glass engine is called past glasspane:" \
    '(^|[^a-z_])glass\.(Glass|glass_(new|free|prepare|blit|draw|draw_from|invalidate))([^a-z_]|$)' \
    'lib/fui/glass\.fi|lib/fui/glass/|lib/fui/glasspane\.fi'
findings "a module of the glass engine is imported past fui.glass:" \
    '^import fui\.glass\.' 'lib/fui/glass\.fi|lib/fui/glass/'
findings "a pane has a fixed place again:" \
    '(^|[^A-Z_])(PANE|SLOT)_(MENU|MODAL|DIALOG|TITLE|TITLEBAR|BAR|TIP|TOOLTIP)([^A-Z_]|$)' ' '
# examples/codehub paints on a bare canvas without the widget tree, it has no box to ask
findings "a surface blurs its backdrop with the painter's frost:" \
    'effect\.(frost_rects?|glass_area|glass_round|backdrop_blur)' 'lib/fui/effect\.fi|lib/fui/gpu\.fi|examples/codehub/'

if [ -n "$bad" ]; then
    echo "glass: use backdrop-filter, lay.glass or glasspane"
    printf '%s' "$bad"
    exit 1
fi
echo "glass: OK"
