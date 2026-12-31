#!/usr/bin/env bash
# tools/mc/server/stations_run.sh -- the work windows (stonecutter, grindstone, smithing table, anvil, enchanting table,
# brewing stand) of the Firn
# server against vanilla 1.20.1. Env: BOX_ONLY=stonecutter,grindstone,smithing,anvil,enchanting,brewing
exec env BOX_PROTOCOL=763 BOX_BOT=bot_stations.cjs bash "$(dirname "$0")/box_run.sh"
