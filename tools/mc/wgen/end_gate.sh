#!/usr/bin/env bash
# End cities with their ships as blocks, containers and residents: Firn against vanilla terrain, structure
# placement and features.
# Env: END_CHUNKS="seed:cx:cz ..." (targets of one seed back to back), KEEP=<dir> keeps the dumps.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/wgen/struct_env.sh
export WG_DIM=end
# City starts and the chunks their ships cover.
CHUNKS=${END_CHUNKS:-"5:-95:-19 5:-96:-19 5:-95:-18 5:-93:-24 5:-93:-23 5:-94:-24 5:-95:3 5:-95:5 5:-96:5 5:-96:6 \
5:-36:64 5:-95:-97 5:-95:-101 5:-95:-100"}
ERR=0

struct_probe village_probe
struct_data
struct_block_oracle
gate_structures end "$CHUNKS" end_cities

[ $ERR = 0 ] && echo "mc/wgen end cities: all ok" || echo "mc/wgen end cities: FAILED"
exit $ERR
