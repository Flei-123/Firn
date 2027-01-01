#!/usr/bin/env bash
# tools/mc/server/mob_gear_run.sh -- equipment of mobs vs vanilla 1.20.1: what fresh zombies and skeletons wear on hard in an old
#   world, picking up a sword and dropping it again. About three minutes.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/server/mob_pair.sh
ERR=0
pair_run bot_mobgear.cjs hard
node "$TOOLS/check_mobgear.cjs" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (a server without armor must fail):"
FALSIFIED=$(node "$TOOLS/check_mobgear.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep -q "FAIL  zombies in armor" <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
exit $ERR
