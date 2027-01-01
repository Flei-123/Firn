#!/usr/bin/env bash
# tools/mc/server/mob_kinds_run.sh -- wither skeleton, zombified piglin, endermite and mooshroom vs vanilla 1.20.1: what they hold,
#   whom they attack, what their hit and a player's tools do. About two minutes.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/server/mob_pair.sh
ERR=0
pair_run bot_mobkinds.cjs normal
node "$TOOLS/check_mobkinds.cjs" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (a peaceful wither skeleton must fail):"
FALSIFIED=$(node "$TOOLS/check_mobkinds.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep -q "FAIL  wither_skeleton withers" <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
exit $ERR
