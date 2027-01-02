#!/usr/bin/env bash
# tools/mc/server/firework_run.sh -- firework rockets (on a block, under a ceiling, crossbow, dispenser, elytra) behave like in
#   vanilla 1.20.1. An edited vanilla line must be detected. FIREWORK_KEEP=<dir> keeps the logs.
set -uo pipefail
BOT=firework_bot.cjs
BOT_NAME=Rocketeer
PHASES=run
. "$(dirname "$0")/restart_pair.sh"
restart_pair
[ -n "${FIREWORK_KEEP:-}" ] && mkdir -p "$FIREWORK_KEEP" && cp "$W"/*.txt "$W"/*.err "$W"/*.log "$FIREWORK_KEEP"/ 2>/dev/null
ERR=0
echo "vanilla:"; cat "$W/vanilla-run.txt"
# Every scenario must have happened on vanilla: a broken bot would otherwise agree with itself.
{ grep -qx 'multi.rockets 3' "$W/vanilla-run.txt" && grep -qx 'glide.flag true' "$W/vanilla-run.txt" &&
    grep -q '^dispenser.shot angled=true' "$W/vanilla-run.txt" && grep -qx 'blast.burst true' "$W/vanilla-run.txt" &&
    grep -qx 'glide.landed true' "$W/vanilla-run.txt"; } || { echo "  FAIL  vanilla scenario incomplete"; ERR=1; }
if diff "$W/vanilla-run.txt" "$W/firn-run.txt" >"$W/diff"; then echo "  ok    firn matches vanilla"
else echo "  FAIL  firn differs (< vanilla, > firn):"; cat "$W/diff"; ERR=1; fi
sed 's/^multi.wear .*/multi.wear 1/' "$W/vanilla-run.txt" >"$W/neg.txt"
diff "$W/neg.txt" "$W/firn-run.txt" >"$W/neg.diff"
if grep -qx '< multi.wear 1' "$W/neg.diff"; then echo "  ok    negative control detected"
else echo "  FAIL  negative control not detected"; ERR=1; fi
exit $ERR
