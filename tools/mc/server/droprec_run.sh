#!/usr/bin/env bash
# tools/mc/server/droprec_run.sh -- dropped items and experience orbs survive a restart like in vanilla 1.20.1, and keep their
#   age. An edited vanilla line must be detected. DROPREC_KEEP=<dir> keeps the logs.
set -uo pipefail
BOT=droprec_bot.cjs
BOT_NAME=Dropper
. "$(dirname "$0")/restart_pair.sh"

# The age in ticks of every saved item and orb of firnmc-server, read from its entity file.
after_life() { # server phase
    [ "$1" = firn ] || return 0
    python3 -I "$TOOLS/record_ages.py" "$W/firn" > "$W/ages-$2.txt" || fail "no entity file after $2"
}
restart_pair
[ -n "${DROPREC_KEEP:-}" ] && mkdir -p "$DROPREC_KEEP" && cp "$W"/*.txt "$W"/*.err "$W"/*.log "$DROPREC_KEEP"/ 2>/dev/null
ERR=0
echo "vanilla:"; cat "$W/vanilla-read.txt"
# Three items, two orbs, two pickups and the experience line: fewer means the scenario failed, not that the servers agree.
{ [ "$(grep -c '^item ' "$W/vanilla-read.txt")" -eq 3 ] && [ "$(grep -c '^orb ' "$W/vanilla-read.txt")" -eq 2 ] &&
    [ "$(grep -c '^picked ' "$W/vanilla-read.txt")" -eq 2 ] && grep -qx 'xp 37' "$W/vanilla-read.txt"; } || { echo "  FAIL  vanilla scenario incomplete"; ERR=1; }
if diff "$W/vanilla-read.txt" "$W/firn-read.txt" >"$W/diff"; then echo "  ok    firn matches vanilla"
else echo "  FAIL  firn differs (< vanilla, > firn):"; cat "$W/diff"; ERR=1; fi
sed 's/^orb 37 /orb 38 /' "$W/vanilla-read.txt" >"$W/neg.txt"
diff "$W/neg.txt" "$W/firn-read.txt" >"$W/neg.diff"
if grep -q '^< orb 38 ' "$W/neg.diff"; then echo "  ok    negative control detected"
else echo "  FAIL  negative control not detected"; ERR=1; fi
echo "ages after write: $(tr '\n' ' ' < "$W/ages-write.txt")  after read: $(tr '\n' ' ' < "$W/ages-read.txt")"
# The stick and the small orb stay through both lives; their age must grow on, not start again.
for kind in item xp_orb; do
    before=$(awk -v k=$kind '$1 == k { if (!n++ || $2 < min) min = $2 } END { print min + 0 }' "$W/ages-write.txt")
    after=$(awk -v k=$kind '$1 == k { if ($2 > max) max = $2 } END { print max + 0 }' "$W/ages-read.txt")
    if [ "$before" -ge 800 ] && [ "$after" -ge $((before + 40)) ]; then echo "  ok    $kind age goes on ($before -> $after)"
    else echo "  FAIL  $kind age lost ($before -> $after)"; ERR=1; fi
done
exit $ERR
