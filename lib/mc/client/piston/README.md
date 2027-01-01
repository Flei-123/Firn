# lib/mc/client/piston

Moving pistons. The server only sends a block action; like vanilla the client runs the stroke itself with the server's
piston code (`server/block/piston`, `pn_base.replay`) over its own world and draws what is on the way.

- `feature.fi` the hooks (listed in `cl_features.fi`), protocol 763; `MCPLAY_PISTONS=0` is the negative control;
  `MCPLAY_PISTON_HOLD=1` keeps strokes half way for the gate.
- `sim.fi` the block engine without block kinds, `pose.fi` offsets and head arm, `draw.fi` the quads.
- Gates: `tools/mc/play/run_pistons.sh`, `tests/8021_mc_piston_client.fi`.
- Missing: the piston does not push the own player.
