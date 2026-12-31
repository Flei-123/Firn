# block/fire

Fire, soul fire, lava igniting things, flint and steel. `fr_bind.fire_bind` is called from `sv_block_kinds.fi`;
`play/play_place.fi` calls `fr_use.ignite`. Game rule `doFireTick` and the difficulty reach the block code as
`Rs.fire_tick` / `Rs.difficulty` (`block/random/rt_run.read_conditions`).

Not modelled: the biomes where fire burns out faster (humid biomes).

Gate: `tools/mc/server/rs_run.sh fire` (against vanilla 1.20.1).
