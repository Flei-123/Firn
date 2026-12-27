#!/usr/bin/env bash
# Proof of parallel.sh: same counts and order as a serial loop, a red and a crashed item stay
# red, serial items never overlap another, and the job limit holds.
set -uo pipefail
. "$(dirname "$0")/parallel.sh"
D=$(mktemp -d)
trap 'rm -rf "${D:?}"' EXIT
failures=0
check() { "${@:2}" || { echo "  FAIL  $1"; failures=$((failures + 1)); }; }

worker() {   # an item is a file holding "green", "red" or "crash"
    case $(head -n 1 "$1") in
        green*) sleep 0.0$((RANDOM % 5)); echo "@ok"; echo "+seen 1" ;;
        red*) echo "@bad $1"; echo "+seen 1"; echo "!differing $1" ;;
        crash*) kill -9 "$BASHPID" ;;
    esac
}
passed=0; failed=0
ok() { passed=$((passed + 1)); }
bad() { failed=$((failed + 1)); }
for i in $(seq 1 30); do echo green > "$D/$i"; done
items() { for i in $(seq 1 30); do echo "$D/$i"; done; }

run() {   # fills out, rc and the counters
    passed=0; failed=0; seen=0; differing=""; first=""
    out=$(items | TEST_JOBS=$1 par_each worker "${2:-}"); rc=$?
    par_tally <<< "$out" > /dev/null
}

run 1; serial="$passed $failed $seen"
run 8; check "parallel counts equal serial ones" [ "$passed $failed $seen" = "$serial" ]
check "all green returns 0" [ "$rc" -eq 0 ]

echo red > "$D/7"
run 8
check "a red item is counted" [ "$passed $failed $seen" = "29 1 30" ]
check "it is named" [ "$first" = "$D/7" ]
echo crash > "$D/9"
run 8
check "a crashed worker fails the run" [ "$rc" -ne 0 ]
check "and is counted as red" [ "$failed" -eq 2 ]

order_worker() { sleep 0.0$((RANDOM % 9)); echo "${1##*/}"; }
check "output keeps the input order" [ "$(items | par_each order_worker | tr '\n' ' ')" = "$(seq 1 30 | tr '\n' ' ')" ]

# Every worker marks itself; a serial one must be alone, the others at most TEST_JOBS.
mkdir "$D/live"
live_worker() {
    : > "$D/live/${1##*/}"
    sleep 0.1
    echo "$(head -n 1 "$1") $(ls "$D/live" | wc -l)"
    rm "$D/live/${1##*/}"
}
for i in $(seq 1 30); do echo green > "$D/$i"; done
echo alone > "$D/3"; echo alone > "$D/20"
printf 'alone\ttest\n' > "$D/table"
seen_live=$(items | TEST_JOBS=4 par_each live_worker "$D/table")
check "a serial item runs alone" [ "$(grep -c '^alone 1$' <<< "$seen_live")" -eq 2 ]
check "the job limit holds" [ "$(awk '$2 > 4' <<< "$seen_live" | wc -l)" -eq 0 ]
# Items of uneven length with a table: the second half still has to run side by side.
uneven_worker() {
    : > "$D/live/${1##*/}"
    sleep "0.$((RANDOM % 4 + 1))"
    ls "$D/live" | wc -l
    rm "$D/live/${1##*/}"
}
for i in $(seq 1 100); do echo green > "$D/$i"; done
late=$(seq 1 100 | sed "s|^|$D/|" | TEST_JOBS=8 par_each uneven_worker "$D/table" | sed -n '51,90p' | awk '{ s += $1 } END { print int(s / NR) }')
check "the items stay parallel to the end (late average: $late)" [ "$late" -ge 4 ]
check "the cap bounds TEST_JOBS" [ "$(TEST_JOBS=999 par_jobs)" -eq "$PAR_JOBS_MAX" ]

echo "parallel.sh: $failures failure(s)"
[ "$failures" -eq 0 ]
