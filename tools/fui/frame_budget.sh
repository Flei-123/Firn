#!/usr/bin/env bash
# SPDX-License-Identifier: MPL-2.0
# tools/fui/frame_budget.sh -- THE FRAME TIME LIMITS, judged in one place.
#
#     bash tools/fui/frame_budget.sh <program> [arguments]
#
# The program (built with --opt-level=release-fast) prints "FRAME_MS <state> <ms>" lines, or
# "FRAME_MS <state> <ms> limit <ms>" for a state with its own budget instead of the 16 ms of a frame
# (tools/fui/frametime.fi), and does not judge them. It runs up to five times and every state counts
# with its MINIMUM over the runs so far: the load of the shared server slows single runs down, a real
# slowdown is slow in every run. An exit code other than 0 is a failed check of the program: red at
# once, never repeated.
# Last line: FRAME BUDGET PASSED. Self-test: tools/fui/check_frame_budget.sh.
set -uo pipefail
LIMIT_MS=16
RUNS=5

D=$(mktemp -d)
trap 'rm -rf "$D"' EXIT

# One line per state with its minimum over all runs. Exit code 1 = a state over the limit, 2 = nothing measured.
judge() {
    awk -v limit="$LIMIT_MS" '
        sub(/^FRAME_MS /, "") {
            own = ""
            if (match($0, / limit [0-9.]+$/)) {
                own = substr($0, RSTART + 7)
                $0 = substr($0, 1, RSTART - 1)
            }
            ms = $NF + 0
            sub(/ [^ ]+$/, "")
            if (!($0 in min) || ms < min[$0]) min[$0] = ms
            max_ms[$0] = own == "" ? limit : own + 0
        }
        END {
            for (state in min) {
                printf "  %-40s %6.2f ms  (limit %g)\n", state, min[state], max_ms[state]
                states++
                slow += (min[state] > max_ms[state])
            }
            exit !states ? 2 : (slow > 0)
        }' "$D"/run*.log | sort
}

for run in $(seq "$RUNS"); do
    if ! "$@" > "$D/run$run.log" 2>&1; then
        grep -v '^  ok ' "$D/run$run.log" | tail -n 20
        echo "  FAIL  a check of the program failed (run $run)"
        exit 1
    fi
    judge > "$D/minima"
    verdict=$?
    [ "$verdict" -eq 1 ] || break
    echo "  run $run: a frame over its limit at load $(cut -d' ' -f1 /proc/loadavg)"
done

echo "  checks ok: $(grep -c '^  ok ' "$D/run1.log")"
cat "$D/minima"
grep -E '^(NAV|SCAN)_MS ' "$D/run1.log"
case $verdict in
    0) echo "FRAME BUDGET PASSED" ;;
    1) echo "  FAIL  a frame took longer than its limit in all $RUNS runs" ;;
    *) echo "  FAIL  the program printed no FRAME_MS line" ;;
esac
exit "$verdict"
