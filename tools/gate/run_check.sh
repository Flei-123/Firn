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
    timeout "${GATE_CHECK_TIMEOUT:-900}" bash -c "$command" > "$log" 2>&1
    rc=$?
fi
sed -n 's/^RED //p' "$log" > "$GATE_LOGS/$name.red"
if [ "$rc" -ne 0 ] && [ ! -s "$GATE_LOGS/$name.red" ]; then
    echo "$name" > "$GATE_LOGS/$name.red"
fi
echo "  $name: exit $rc, $((SECONDS - started)) s"
