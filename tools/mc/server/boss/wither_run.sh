#!/usr/bin/env bash
# tools/mc/server/boss/wither_run.sh -- the wither against vanilla 1.20.1: build, arrival, boss bar, skulls, damage, death with
#   the nether star, and a restart in the middle of a second fight; with a negative control.
set -uo pipefail
cd "$(dirname "$0")/../../../.."
. tools/mc/server/boss/boss_pair.sh
JUDGE=tools/mc/server/mob_judge.cjs
ERR=0
boss_setup
for stage in fight restart; do
    boss_start
    boss_bots tools/mc/server/boss/bot_wither.cjs "$stage"
    boss_stop
    echo "stage $stage:"
    node "$JUDGE" "$W/$stage.vanilla.json" "$W/$stage.firn.json" || ERR=1
done
echo "negative control (a falsified fact must fail):"
# The judge exits 1 on the falsified fact, so its output is taken first.
FALSIFIED=$(node "$JUDGE" "$W/fight.vanilla.json" "$W/fight.firn.json" --falsify)
if grep 'FAIL .*falsified' >/dev/null <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
[ $ERR = 0 ] && echo "RESULT: wither gate green" || echo "RESULT: wither gate red"
exit $ERR
