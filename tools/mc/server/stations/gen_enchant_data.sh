#!/usr/bin/env bash
# tools/mc/server/stations/gen_enchant_data.sh -- regenerates lib/mc/server/enchant/enchant_table.fi from the user's 1.20.1 jar.
exec "$(dirname "$0")/gen_jar_table.sh" EnchantDump EIR lib/mc/server/enchant/enchant_table.fi ENCHANT_DATA gen_enchant_data.sh
