#!/usr/bin/env bash
# tools/mc/server/cart_run.sh -- rails and minecarts vs vanilla 1.20.1: the same bots lay track, place, ride and break carts on both
# servers and every fact line must match. A deliberately edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=cart_bot.cjs
EXPECT=18
. tools/mc/server/vehicle_env.sh
