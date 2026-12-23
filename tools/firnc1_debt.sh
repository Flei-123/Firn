#!/usr/bin/env bash
# Ratchet for what firnc1 still owes firnc0: the tests it skips and the known
# deviations of tools/diff_c0c1.sh. Both numbers may only fall. Lower the limit
# in tools/firnc1_debt.limits whenever one does.
set -euo pipefail
cd "$(dirname "$0")/.."
# shellcheck source=firnc1_debt.limits
source tools/firnc1_debt.limits

skips=$( (grep -rl --include='*.fi' --exclude-dir=stable '^// firnc1_skip' tests || true) | wc -l)
known=$( (grep -vE '^[[:space:]]*(#|$)' tools/diff_c0c1.known || true) | wc -l)
status=0

check() {
    local what=$1 now=$2 limit=$3
    if [ "$now" -gt "$limit" ]; then
        echo "RATCHET  $what: $now, limit $limit. Port the feature to firnc1 instead."
        status=1
    elif [ "$now" -lt "$limit" ]; then
        echo "RATCHET  $what: $now, limit $limit. Lower the limit to $now."
        status=1
    fi
}

check "firnc1_skip markers" "$skips" "$MAX_SKIPS"
check "known deviations" "$known" "$MAX_KNOWN"
exit "$status"
