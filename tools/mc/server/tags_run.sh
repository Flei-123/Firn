#!/usr/bin/env bash
# tools/mc/server/tags_run.sh -- common /summon tags vs vanilla 1.20.1: gravity, sound, name, AI, tags,
# passengers. The same bots run on both servers and every fact line must match; an edited vanilla line must be detected.
set -uo pipefail
cd "$(dirname "$0")/../../.."
BOT=tags_bot.cjs
EXPECT=15
. tools/mc/server/vehicle_env.sh
