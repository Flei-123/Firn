#!/usr/bin/env bash
# tools/mc/server/mob_variants_run.sh -- husk and stray vs vanilla 1.20.1 on a flat world (mob_vs_vanilla.sh). About two minutes.
exec bash "$(dirname "$0")/mob_vs_vanilla.sh" bot_mob_variants.cjs check_mob_variants.cjs "a husk on fire" "the husk does not burn"
