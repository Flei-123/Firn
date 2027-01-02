#!/usr/bin/env bash
# tools/mc/server/mob_group_run.sh <bot.cjs> [difficulty] [scenario,...] -- one group scenario against vanilla 1.20.1 and Firn at once, every fact
#   compared, with a falsified negative control. Groups: bot_mobhostile.cjs, bot_mobpets.cjs,
#   bot_mobnether.cjs, bot_mobpiglin.cjs, bot_mobwater.cjs, bot_mobillager.cjs, bot_mobraid.cjs, bot_mobride.cjs,
#   bot_mobsea.cjs, bot_mobair.cjs, bot_mobmisc.cjs, bot_mobwild.cjs, bot_mobdoors.cjs.
set -uo pipefail
BOT=${1:?usage: mob_group_run.sh <bot.cjs> [difficulty]}
DIFFICULTY=${2:-hard}
cd "$(dirname "$0")/../../.."
. tools/mc/server/mob_pair.sh
ERR=0
pair_run "$BOT" "$DIFFICULTY" "${@:3}"
node "$TOOLS/mob_judge.cjs" "$W/vanilla.json" "$W/firn.json" || ERR=1
echo "negative control (a falsified fact must fail):"
# The judge exits 1 on the falsified fact, so its output is taken first.
FALSIFIED=$(node "$TOOLS/mob_judge.cjs" "$W/vanilla.json" "$W/firn.json" --falsify)
if grep 'FAIL .*falsified' >/dev/null <<< "$FALSIFIED"; then echo "  ok    falsified value detected"
else echo "  FAIL  falsified value not detected"; ERR=1; fi
exit $ERR
