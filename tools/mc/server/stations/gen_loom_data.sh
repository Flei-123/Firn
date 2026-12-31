#!/usr/bin/env bash
# tools/mc/server/stations/gen_loom_data.sh -- regenerates lib/mc/server/recipes/loom_table.fi from the user's 1.20.1 jar.
exec "$(dirname "$0")/gen_jar_table.sh" LoomDump NI lib/mc/server/recipes/loom_table.fi LOOM_DATA gen_loom_data.sh
