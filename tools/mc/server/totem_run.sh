#!/usr/bin/env bash
# tools/mc/server/totem_run.sh -- the totem of undying vs vanilla 1.20.1: both hands, effects, what is used up,
# /kill. The same bots run on both servers and every fact line must match; an edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=totem_bot.cjs
EXPECT=5
. tools/mc/server/vehicle_env.sh
