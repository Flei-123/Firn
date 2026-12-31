#!/usr/bin/env bash
# Mineshafts as blocks against vanilla: corridors, crossings, stairs, dirt room, chest carts and spider spawners.
# Env: MINESHAFT_CHUNKS="seed:cx:cz ..." (targets of one seed back to back), KEEP=<dir> keeps the dumps.
set -uo pipefail
cd "$(dirname "$0")/../../.."
. tools/mc/wgen/struct_env.sh
# A normal mineshaft of seed 5 and a badlands one of seed 11.
CHUNKS=${MINESHAFT_CHUNKS:-"5:-20:-6 5:-20:-3 5:-19:-6 5:-19:-4 5:-19:-3 5:-18:-9 5:-18:-8 5:-18:-7 5:-18:-6 5:-18:-5 5:-18:-4 5:-18:-3 5:-18:-2 5:-17:-8 5:-17:-7 5:-17:-6 5:-17:-5 5:-17:-4 5:-17:-3 5:-17:-2 5:-16:-8 5:-16:-7 5:-16:-6 5:-16:-5 5:-16:-4 5:-16:-3 5:-16:-2 5:-15:-8 5:-15:-5 5:-15:-4 5:-14:-5 5:-14:-4 5:-14:-3 5:-13:-5 5:-12:-5 5:-12:-4 11:21:14 11:22:14 11:22:16 11:23:14 11:23:16 11:23:19 11:24:15 11:24:17 11:24:19 11:24:21 11:25:12 11:25:14 11:25:17 11:26:14 11:26:16 11:26:18"}
ERR=0

struct_probe village_probe
struct_data
struct_block_oracle

check_blocks "mineshaft blocks identical" full $CHUNKS
[ $ERR = 0 ] && echo "  ok    structures covered: $(grep -o ']: start [-0-9]* [a-z_]*' "$W/report_full.txt" \
    | awk '{print $NF}' | sort | uniq -c | tr -s ' \n' ' ')"
# Mineshaft placement ignores the salt (spacing 1, frequency only), so the control changes the wood instead.
cp -r "$W/data" "$W/bad"
sed -i 's/"mineshaft_type": *"normal"/"mineshaft_type": "mesa"/' "$W/bad/structure/mineshaft.json"
expect_red "$W/bad" $CHUNKS

[ $ERR = 0 ] && echo "mc/wgen mineshaft: all ok" || echo "mc/wgen mineshaft: FAILED"
exit $ERR
