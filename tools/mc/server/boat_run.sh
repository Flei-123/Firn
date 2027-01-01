#!/usr/bin/env bash
# tools/mc/server/boat_run.sh -- boats vs vanilla 1.20.1: the same bots place, ride, steer, break and load boats on both
# servers and every fact line must match. A deliberately edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=boat_bot.cjs
EXPECT=12
. tools/mc/server/vehicle_env.sh
