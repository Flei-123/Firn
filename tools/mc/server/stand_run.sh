#!/usr/bin/env bash
# tools/mc/server/stand_run.sh -- armour stands vs vanilla 1.20.1: placing, dressing, poses, breaking, drops,
# explosion, falling, /summon. The same bots run on both servers and every fact line must match; an edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=stand_bot.cjs
EXPECT=25
. tools/mc/server/vehicle_env.sh
