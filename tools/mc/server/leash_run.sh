#!/usr/bin/env bash
# tools/mc/server/leash_run.sh -- leads vs vanilla 1.20.1: tying, refusing, pulling, tearing,
# fence knots, death. The same bots run on both servers and every fact line must match; an edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=leash_bot.cjs
EXPECT=11
. tools/mc/server/vehicle_env.sh
