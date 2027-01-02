#!/usr/bin/env bash
# tools/mc/server/special_run.sh -- crafting recipes that read item tags (fireworks, dyeing, banners, shields, stew, arrows,
#   repair, copies, decorated pot) make what vanilla 1.20.1 makes. An edited vanilla line must be detected.
#   SPECIAL_KEEP=<dir> keeps the logs.
set -uo pipefail
BOT=special_bot.cjs
BOT_NAME=Crafter
PHASES=run
# firnmc-server reads the recipes from the game jar.
EXTRA_PROPS="game-jar=${MC_JARS:-/root/.w5/jars}/server-1.20.1.jar"
. "$(dirname "$0")/restart_pair.sh"
restart_pair
[ -n "${SPECIAL_KEEP:-}" ] && mkdir -p "$SPECIAL_KEEP" && cp "$W"/*.txt "$W"/*.err "$W"/*.log "$SPECIAL_KEEP"/ 2>/dev/null
ERR=0
cat "$W/vanilla-run.txt" | cut -c1-200
# The three cases that must stay empty, and results for all others: else the bot, not the servers, decided the outcome.
{ [ "$(grep -c ' result=empty' "$W/vanilla-run.txt")" -eq 3 ] && [ "$(grep -c ' result=' "$W/vanilla-run.txt")" -eq 21 ]; } ||
    { echo "  FAIL  vanilla scenario incomplete"; ERR=1; }
if diff "$W/vanilla-run.txt" "$W/firn-run.txt" >"$W/diff"; then echo "  ok    firn matches vanilla"
else echo "  FAIL  firn differs (< vanilla, > firn):"; cat "$W/diff"; ERR=1; fi
sed 's/^rocketPlain result=firework_rocketx3/rocketPlain result=firework_rocketx2/' "$W/vanilla-run.txt" >"$W/neg.txt"
diff "$W/neg.txt" "$W/firn-run.txt" >"$W/neg.diff"
if grep -q '^< rocketPlain result=firework_rocketx2' "$W/neg.diff"; then echo "  ok    negative control detected"
else echo "  FAIL  negative control not detected"; ERR=1; fi
exit $ERR
