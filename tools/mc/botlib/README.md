# botlib

Shared helpers for the node bots of the Minecraft gates.

- `server_clock.cjs`: `ServerClock`, waits in server seconds (counted `update_time` packets) instead of wall-clock time.
  Used by `tools/mc/wgen/pkt_bot*.cjs` and `portal_bot*.cjs`. Rule: a bot that waits for the EFFECT of a command
  waits on the server clock; `setTimeout` is only for pacing packets and for the final give-up timer.
- Test: `node tools/mc/botlib/server_clock_test.cjs` (run by `tools/mc/run.sh`).
