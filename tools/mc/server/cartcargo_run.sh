#!/usr/bin/env bash
# tools/mc/server/cartcargo_run.sh -- vs vanilla 1.20.1: hoppers feeding and draining a chest cart, the rails a lit TNT cart
# spares, the fall that sets it off. The same bots run on both servers and every fact line must match; an edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=cartcargo_bot.cjs
EXPECT=5
. tools/mc/server/vehicle_env.sh
