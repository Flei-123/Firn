#!/usr/bin/env bash
# Ancient city as blocks (jigsaw, degradation processors, sculk patches): Firn against vanilla terrain, structure
# placement and features.
# Env: CITY_CHUNKS="seed:cx:cz ..." (targets of one seed back to back), KEEP=<dir> keeps the dumps.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/wgen/struct_env.sh
CHUNKS=${CITY_CHUNKS:-"42:50:-47 42:51:-47 42:52:-47 42:51:-46 42:51:-48 42:49:-45 42:54:-49 42:54:-46 42:55:-46 42:47:-46"}
ERR=0

struct_probe village_probe
struct_data
struct_block_oracle
gate_structures ancient_city "$CHUNKS" ancient_cities

[ $ERR = 0 ] && echo "mc/wgen ancient city: all ok" || echo "mc/wgen ancient city: FAILED"
exit $ERR
