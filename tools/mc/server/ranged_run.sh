#!/usr/bin/env bash
# tools/mc/server/ranged_run.sh -- crossbow, trident, their enchantments and the throwing drowned against vanilla 1.20.1.
#   Same two servers and switches as mob_arms_run.sh.
exec env PAIR_BOT=bot_ranged.cjs PAIR_CHECK=check_ranged.cjs PAIR_FALSIFIED="FAIL  firn: multishot looses three arrows" \
    bash "$(dirname "$0")/mob_arms_run.sh"
