#!/usr/bin/env bash
# tools/mc/server/itemrec_run.sh -- enchanted, named items in a chest cart, chest boat, armour stand, frame, allay and a thrown
#   trident survive a restart like in vanilla 1.20.1. An edited vanilla line must be detected. ITEMREC_KEEP=<dir> keeps the logs.
set -uo pipefail
BOT=itemrec_bot.cjs
BOT_NAME=Boater
. "$(dirname "$0")/restart_pair.sh"
restart_pair
[ -n "${ITEMREC_KEEP:-}" ] && mkdir -p "$ITEMREC_KEEP" && cp "$W"/*.txt "$W"/*.err "$W"/*.log "$ITEMREC_KEEP"/ 2>/dev/null
ERR=0
echo "vanilla:"; cat "$W/vanilla-read.txt"
# Six holders, all with their enchantment: fewer means the scenario failed, not that the servers agree.
[ "$(grep -c Enchantments "$W/vanilla-read.txt")" -eq 6 ] || { echo "  FAIL  vanilla did not keep all six items"; ERR=1; }
if diff "$W/vanilla-read.txt" "$W/firn-read.txt" >"$W/diff"; then echo "  ok    firn matches vanilla"
else echo "  FAIL  firn differs (< vanilla, > firn):"; cat "$W/diff"; ERR=1; fi
sed '1s/Cart/Lost/' "$W/vanilla-read.txt" >"$W/neg.txt"
diff "$W/neg.txt" "$W/firn-read.txt" >"$W/neg.diff"
if grep -q '^< chest_minecart .*Lost' "$W/neg.diff"; then echo "  ok    negative control detected"
else echo "  FAIL  negative control not detected"; ERR=1; fi
exit $ERR
