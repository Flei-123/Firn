# ent
Entities of one dimension.
- `ent_table.fi`: storage, packets of a version (`WireOps`). `ent_kind.fi`: one entry per kind (size, tracking, tick, metadata). `ent_kinds.fi` registers them.
- `ent_spawn.fi`: the only way to create an entity. `ent_phase.fi`: players, ticks, tracking, removal. `ent_track.fi`: vanilla `ServerEntity` rules.
- `ent_slots.fi`: a bit per used slot. Every walk over the table uses `table_next`/`table_prev`, never every slot.
- `ent_move.fi`: box against block shapes incl. step height; `ent_world.fi` feeds it the blocks; `ent_physics.fi` moves an entity; `ent_fluid.fi`: depth and current.
- `ent_piston.fi`: pistons carry entities; `ent_moving.fi`: the boxes of blocks on the move (also seen by `ent_world.fi`). Gate: `tools/mc/server/rs_run.sh piston`.
- `ent_persist.fi`: the entity file of a generated world (claimed chunks, crystals, records of mobs and arrows), words coded by `ent_codec.fi`.
- `ent_record.fi`: what can be put away as a record (`ent_item_persist.fi`: dropped items; `common/pose_persist.fi`: name, position and motion words). `ent_store.fi`: entities of unloaded chunks wait there until a player sees them again.
- `ent_index.fi`: who is near, by 4x4 block column, and which search predicates match anything; rebuilt every tick. Searches go through it, not through the whole table.
- `ent_item.fi`, `ent_falling.fi`, `ent_crystal.fi`: kinds; `hanging/`: item frames and paintings; `armor_stand/`; `leash/`: leads and fence knots. `ent_equipment.fi`: the worn-items packet. `ent_item_nbt.fi`: /summon item tags. `ent_player.fi`: the player behind an attack. `ent_meta.fi`: synced data as a list, written by the adapters.
Who sees an entity is `Entity.track`, a `session/slot_set`. `/summon` NBT: `../sv_summon_nbt.fi` (gate `tools/mc/server/summon_run.sh`). Many players: `tools/mc/server/crowd_run.sh`.
A new kind: own file with `*_kind()` and `*_tick`, one line in `ent_kinds.fi`, kind-specific state behind `Entity.data`, freed in `released`.
Tests: `tests/6500_mc_ent_move.fi`, `tests/6665_mc_ent_index.fi`, `tests/6666_mc_server_shortcuts.fi`, `tests/8880_mc_nearest_entity.fi`; gates `tools/mc/server/ent_run.sh`, `ent_run_v777.sh`.
