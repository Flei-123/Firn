# block
Block kinds that are neither redstone nor fluid. Each file registers a `rs_core.Comp` (placed, shape, neighbor_changed, tick, random_tick, use_block,
place_state, removed) and is bound in `sv_block_kinds.fi`. Never test for block names elsewhere: facts such as "replaceable" come from `mc_bdata`.
- `bk_gravity.fi`: sand, gravel, anvils, concrete powder. The falling entity is `ent/ent_falling.fi`. Gate: `tools/mc/server/rs_run.sh fluid`.
