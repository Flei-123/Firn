# block/piston
Pistons, sticky pistons, slime and honey. `pn_base.piston_bind` registers base and head (from `sv_block_kinds.fi`);
`sv_rs_host.redstone_phase` runs the queued block events and then the moving blocks.

| File | Content |
|---|---|
| `pn_base.fi` | power check, block events, extend/retract, the head |
| `pn_move.fi` | vanilla `moveBlocks`: writes and update order |
| `pn_resolve.fi` | vanilla `PistonStructureResolver`: what moves and what breaks |
| `pn_moving.fi` | moving_piston cells until the carried block arrives |

State between ticks: `rs/rs_piston_state.fi`. Hosts see a stroke through two `Rs` hooks: `block_action` (packet and sound, `sv_effects.fi`) and `mover_step`
(entities, `ent/ent_piston.fi`). Blocks on the move are saved by `be/piston_nbt.fi`.
Gates: `tools/mc/server/rs_run.sh tick` (blocks), `rs_run.sh piston` (packets, entities), `tests/6667_mc_piston_persist.fi`.
