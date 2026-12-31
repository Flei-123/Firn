#!/usr/bin/env bash
# tools/mc/server/mob_spawner_run.sh -- the spawner block vs vanilla 1.20.1 on a flat world (mob_vs_vanilla.sh): egg on spawner,
#   block entity packet, batches, delays, player range and light. About four minutes.
exec bash "$(dirname "$0")/mob_vs_vanilla.sh" bot_mob_spawner.cjs check_mob_spawner.cjs "a mob bred without a player in range" \
    "none without a player in range"
