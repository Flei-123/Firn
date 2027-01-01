#!/usr/bin/env bash
# tools/mc/server/frame_run.sh -- item frames and paintings vs vanilla 1.20.1: placing, filling, turning, comparator, drops,
# support, /summon. The same bots run on both servers and every fact line must match; an edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=frame_bot.cjs
EXPECT=30
. tools/mc/server/vehicle_env.sh
