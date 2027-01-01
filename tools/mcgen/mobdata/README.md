# mobdata
`gen.sh <763|777>` starts the real server classes and dumps per entity type: category, size, eye height, tracking, default attributes and synced data
keys (`MobDump.java`; calls that differ per version in `vNNN/MobApi.java`) into `lib/mc/vNNN/mc_mobdata_vNNN.fi`.
Reader: `lib/mc/mc_mobdata.fi`. Test: `tests/6663_mc_mobdata.fi`.
`gen_spawns.py` (run by `gen.sh`) writes the natural spawn lists per biome into `lib/mc/vNNN/mc_spawndata_vNNN.fi`;
reader: `lib/mc/server/mob/spawn/spawn_data.fi`.
`gen_barter.py <server.jar> <out.fi>` writes `lib/mc/server/mob/piglin/barter_table.fi`.
