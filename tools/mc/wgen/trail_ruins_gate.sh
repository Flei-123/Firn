#!/usr/bin/env bash
# Trail ruins as blocks (capped archaeology processors): Firn against vanilla terrain, structure placement and
# features.
# Env: TRAIL_CHUNKS="seed:cx:cz ..." (targets of one seed back to back), KEEP=<dir> keeps the dumps.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/wgen/struct_env.sh
CHUNKS=${TRAIL_CHUNKS:-"5:14:-47 5:15:-48 5:15:-47 5:16:-48 5:16:-47 5:17:-48 5:17:-47"}
ERR=0

struct_probe village_probe
struct_data
struct_block_oracle
gate_structures trail_ruins "$CHUNKS" trail_ruins

[ $ERR = 0 ] && echo "mc/wgen trail ruins: all ok" || echo "mc/wgen trail ruins: FAILED"
exit $ERR
