#!/usr/bin/env bash
# tools/mc/server/stations/gen_potion_data.sh -- regenerates lib/mc/server/recipes/potion_table.fi from the user's 1.20.1 jar.
exec "$(dirname "$0")/gen_jar_table.sh" PotionDump PMC lib/mc/server/recipes/potion_table.fi POTION_DATA gen_potion_data.sh
