#!/usr/bin/env bash
# tools/mc/server/mobai_run.sh [scenario ...] -- mob behaviour vs vanilla 1.20.1 (loot, fighting, breeding, eggs, hazards, sun, zombie bite):
#   the same bot runs on both servers at once and check_mobai.cjs judges the measurements. About eight minutes.
#   MOB_KEEP=<dir> keeps the recordings, MOB_SRV=<binary> takes a built server.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/server/mob_pair.sh
ERR=0
pair_run bot_mobai.cjs easy "$@"
node "$TOOLS/check_mobai.cjs" "$W/vanilla.json" "$W/firn.json" "$@" || ERR=1
if [ $# -eq 0 ]; then
    echo "negative control (falsified fall damage must fail):"
    # A crashing checker also exits non-zero, so the complaint itself has to be there.
    FALSIFIED=$(node "$TOOLS/check_mobai.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
    if grep -q "FAIL  fall: pig: firn matches" <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
    else echo "  FAIL  falsified value not detected"; ERR=1; fi
fi
exit $ERR
