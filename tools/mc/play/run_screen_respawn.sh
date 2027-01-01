#!/usr/bin/env bash
# tools/mc/play/run_screen_respawn.sh -- gamerule doImmediateRespawn against the official 1.20.1 server: a killed player is alive
# again without a click. SCREEN_NEG=1 leaves the rule off, so the player stays on the death screen and the gate has to FAIL.
set -uo pipefail
GATE=mc-screen-respawn
. "$(dirname "$0")/screen_env.sh"
start_server
start_client
[ "${SCREEN_NEG:-0}" = 1 ] || cmd "gamerule doImmediateRespawn true"
# the server shields a freshly joined player: repeat until the death is on record
for i in $(seq 1 30); do
    cmd "kill $NAME"
    wait_log "$W/server.log" "$NAME was killed\|$NAME died" 2 && break
done
wait_log "$W/server.log" "$NAME was killed\|$NAME died" 1 || fail "the player could not be killed"
for i in $(seq 1 10); do
    before=$(wc -l < "$W/server.log")
    cmd "data get entity $NAME Health"; sleep 0.7
    health=$(tail -n +$((before + 1)) "$W/server.log" | grep 'has the following' | head -1)
    echo "$health" | grep >/dev/null -c ': 20.0f' && break
done
echo "$health" | grep >/dev/null -c ': 20.0f' && ok "the player is alive again without a click" || bad "the player is still dead (server said: ${health:-nothing})"
shot respawn
finish
