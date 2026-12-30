# botlib

Shared helpers for the node bots of the Minecraft gates.

- `server_clock.cjs`: `ServerClock`, waits in server seconds (counted `update_time` packets) instead of wall-clock time.
  Used by `tools/mc/wgen/pkt_bot*.cjs` and `portal_bot*.cjs`. Rule: a bot that waits for the EFFECT of a command
  waits on the server clock; `setTimeout` is only for pacing packets and for the final give-up timer.
- Test: `node tools/mc/botlib/server_clock_test.cjs` (run by `tools/mc/run.sh`).
- `fence.cjs`: `createFence(client)`, waits until everything the last packet caused has arrived (answered completion
  request). Used by `tools/mc/server/{sel_bot,cmd_bot,cmd_capture}.cjs`; `bot777.cjs` follows the same rule on its raw
  socket. Test: `node tools/mc/botlib/fence_test.cjs` (run by `tools/mc/run.sh`).
- `arrivals.cjs`: `Arrivals.after(action)`, waits for the respawn and the position of a dimension change. Used by
  `tools/mc/wgen/pkt_bot*.cjs` and `portal_bot*.cjs`. Test: `node tools/mc/botlib/arrivals_test.cjs`.
- `server_tick.cjs`: `createTick(wire, ...)`, one server tick per acknowledged "stop digging". Used by the placement,
  redstone, fluid and container bots (`tools/mc/server/{place_bot,rs_bot_common,box_wire763,box_wire777}.cjs`) to time
  block behaviour in ticks, not milliseconds.
