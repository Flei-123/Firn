#!/usr/bin/env bash
# tools/mc/server/drop_run.sh -- drop key, /summon boat and boat dispenser vs vanilla 1.20.1: every fact line must match.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=drop_bot.cjs
EXPECT=5
. tools/mc/server/vehicle_env.sh
