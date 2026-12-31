#!/usr/bin/env bash
# tools/mc/server/mob_spawn_run.sh -- natural spawning and despawning vs vanilla 1.20.1 on a flat world (mob_vs_vanilla.sh).
#   About five minutes.
exec bash "$(dirname "$0")/mob_vs_vanilla.sh" bot_mob_spawn.cjs check_mob_spawn.cjs "a monster born in the light" "none born on lit ground"
