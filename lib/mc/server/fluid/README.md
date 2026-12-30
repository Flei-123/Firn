# fluid
Water and lava, ported from vanilla `FlowingFluid`, `WaterFluid`, `LavaFluid`, `LiquidBlock` (1.20.1).
- `fl_state.fi`: packed fluid state and its block state.
- `fl_flow.fi`: the fluid tick: fall, spread towards the nearest drop, sources, draining.
- `fl_block.fi`: liquid blocks and waterlogged blocks as block kinds; lava meets water.
- `fl_push.fi`: surface height and current, for entities.
Gate: `tools/mc/server/rs_run.sh fluid` (states and tick timing against the vanilla server).
