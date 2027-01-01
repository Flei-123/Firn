#!/usr/bin/env bash
# Nether structures as blocks (bastion remnants, fortresses, nether fossils, nether ruined portals): Firn against vanilla
# terrain, structure placement and features.
# Env: NETHER_CHUNKS="seed:cx:cz ..." (targets of one seed back to back), KEEP=<dir> keeps the dumps.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/wgen/struct_env.sh
export WG_DIM=nether
CHUNKS=${NETHER_CHUNKS:-"5:-16:18 5:-15:18 5:-16:19 5:-17:18 5:12:-22 5:13:-22 5:12:-21 5:11:-23 5:-30:-10 5:-30:-8 \
5:-28:-30 5:-28:-8 5:21:22 5:22:22 \
5:-15:-19 5:-11:-20 5:-16:-22 5:-18:-23 5:-14:-23 5:-19:-22 5:-18:-24 5:-21:-24"}
ERR=0

struct_probe village_probe
struct_data
struct_block_oracle
gate_structures nether "$CHUNKS" nether_complexes ruined_portals

[ $ERR = 0 ] && echo "mc/wgen nether structures: all ok" || echo "mc/wgen nether structures: FAILED"
exit $ERR
