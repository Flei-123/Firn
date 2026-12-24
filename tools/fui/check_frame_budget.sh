#!/bin/sh
# SPDX-License-Identifier: MPL-2.0
# tools/fui/check_frame_budget.sh -- frame_budget.sh has teeth, and nothing judges FRAME_MS lines next to it.
cd "$(dirname "$0")/../.." || exit 2
D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT
bad=0

# verdict <wanted exit code> <what> <shell text of the program that is judged>
verdict() {
    printf '#!/bin/sh\n%s\n' "$3" > "$D/program"
    chmod +x "$D/program"
    bash tools/fui/frame_budget.sh "$D/program" > "$D/out" 2>&1
    got=$?
    if [ "$got" != "$1" ]; then
        echo "frame budget: $2: exit code $got, wanted $1"
        cat "$D/out"
        bad=1
    fi
}

verdict 0 "a fast program" 'echo "FRAME_MS open 4.20"'
verdict 0 "one slow run of a fast program" \
    'if [ -e "$0.ran" ]; then echo "FRAME_MS open 4.20"; else : > "$0.ran"; echo "FRAME_MS open 17.80"; fi'
verdict 1 "one state slow in every run" 'echo "FRAME_MS open 4.20"; echo "FRAME_MS drag 16.01"'
verdict 1 "a failed check of the program" 'echo "FRAME_MS open 4.20"; echo "  WRONG  x"; exit 1'
verdict 2 "a program that measures nothing" 'echo "  ok  x"'
verdict 0 "a state within its own budget" 'echo "FRAME_MS page 44.00 limit 45.00"'
verdict 1 "a state over its own budget" 'echo "FRAME_MS tick 1.20 limit 1.00"'

# A second judge: a script that evaluates the lines, or a program that judges its own times.
second="$(grep -rnE --include='*.sh' --exclude=check_frame_budget.sh 'awk.*FRAME_MS' tools
    grep -lx 'import frametime' tools/fui/*_main.fi | xargs grep -nE '(<=?|>=?) 16\.0\b|WRONG[^"]*[0-9] ms' /dev/null)"
if [ -n "$second" ]; then
    echo "frame budget: leave the verdict to tools/fui/frame_budget.sh:"
    echo "$second"
    bad=1
fi

[ "$bad" = 0 ] && echo "frame budget: OK"
exit "$bad"
