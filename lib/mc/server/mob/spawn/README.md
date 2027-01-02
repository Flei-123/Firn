# mob/spawn

Mobs that appear and vanish on their own, after vanilla 1.20.1 (`NaturalSpawner`, `Mob.checkDespawn`).

- `spawn_lists.fi`: the list at a block, a structure's or the biome's (`mobsAt`). `spawn_structure.fi`: which structure override
  applies, from `mc/gen/structure/st_areas` (cached per chunk; seed only, so the same after a restart). Gate `mob_struct_run.sh`.
- `spawn_natural.fi`: every tick, per chunk around the players. Caller: `ent/ent_phase.fi`.
- `spawn_populate.fi`: the animals a new chunk starts with. Caller: `ent/ent_worldgen.fi`.
- `despawn.fi`: who disappears and who stands still out of range. Caller: `mob_tick.fi`.
- `spawn_charge.fi`: spawn costs of the soul sand valley and the warped forest. Gate: `tests/8560_mc_spawn_costs.fi`.
- `spawn_state.fi` (mob caps), `spawn_place.fi` (biome list, room, creation), `spawn_players.fi`.
- `spawn_rules.fi`: placement and light rules; a species names one in `Species.spawn_rule`.
- `spawner.fi`: one spawner block per tick (`BaseSpawner`). Caller: `be/be_tick.fi`.
- `slime_spawn.fi`: slimes on swamp surfaces (moon) and in slime chunks.
- `spawn_data.fi`: biome lists from `mc_spawndata_vNNN` (`tools/mcgen/mobdata/gen_spawns.py`).

A list entry whose species is not simulated spawns nothing, so the others keep their vanilla share.

Gates: `tools/mc/server/mob_spawner_run.sh`, `tools/mc/server/mob_spawn_run.sh` (flat world: night, light, rules, animals, despawn), `mob_populate_run.sh`
(generated world: first animals), `mob_group_run.sh bot_mobwild.cjs` (bats, glow squids), `tests/6664_mc_spawndata.fi`.

Missing: structure spawns in worlds loaded from vanilla files (no generator), the swamp hut cat spawner, patrols, phantoms, wandering trader, unloading of mobs with their chunk.
