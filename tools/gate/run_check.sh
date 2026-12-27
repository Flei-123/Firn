#!/usr/bin/env bash
# Runs one check of checks.list and leaves its failure ids in $GATE_LOGS/<name>.red.
# A check may name single failures with lines "RED <id>"; otherwise its name is the id.
set -uo pipefail
cd "$(dirname "$0")/../.."
name=$1
log=$GATE_LOGS/$name.log
command=$(awk -v n="$name" '$1 == n { $1 = ""; print; exit }' tools/gate/checks.list)
started=$SECONDS
if [ -z "$command" ]; then
    echo "unknown check '$name' (see tools/gate/checks.list)" > "$log"
    rc=2
else
    # Only a hang guard: a loaded server multiplies run times (900 s killed "programs").
    timeout "${GATE_CHECK_TIMEOUT:-4800}" bash -c '. tools/testskip/skip.sh; testskip_run bash -c "$0"' "$command" > "$log" 2>&1
    rc=$?
fi
sed -n 's/^RED //p' "$log" > "$GATE_LOGS/$name.red"
if [ "$rc" -ne 0 ] && [ ! -s "$GATE_LOGS/$name.red" ]; then
    echo "$name" > "$GATE_LOGS/$name.red"
fi
grep -m1 '^skipped, unchanged since' "$log" | sed "s/^/  $name: /"
echo "  $name: exit $rc, $((SECONDS - started)) s"
