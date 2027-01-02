# Mob scale

How long the entity phase takes with thousands of pigs and zombies, in CPU time, in an in-process server with one watching player.

- `run.sh`: the gate (`mobscale` in `tools/mc/play/play.list`). `SCALE_BIG=1` adds 30000 mobs, `SCALE_WORLDGEN=<dir>` real terrain.
- `mob_bench.fi` (one run), `bench_world.fi` (server, player, mobs), `state_hash.fi` (bits of every entity's motion).
- Search short cuts are checked against a full walk by `tests/8880_mc_nearest_entity.fi`.
