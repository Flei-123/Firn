# be

Block entities with slots: position -> record (`be_kind.fi`: which blocks, `be_store.fi`: the records, one store per dimension in
`sv_state.Server.bes`, `be_access.fi`: the record behind a block).

- `be_unpack.fi`: rolls the pending loot of a generated chest on its first access.
- `piston_nbt.fi`: blocks on the move (`rs/rs_piston_state.fi`) as `minecraft:piston` entries of the same file.
- `record_nbt.fi`: 1.20.1 block entity compound, used by `be_persist.fi` and by saved world chunks.
- `be_persist.fi`: `<world dir>/firn_be.nbt`, written with the world save.
- `drops.fi`: contents spill when the block goes away.
- `be_tick.fi`, `furnace.fi`, `brewing.fi`: the per tick work.
- `entity_cargo.fi` the chest of a cart or chest boat as a container for hoppers and droppers (gate `tools/mc/server/cartcargo_run.sh`).
- `transfer.fi` (slot rules between containers), `hopper.fi`, `dispense.fi`, `machine_blocks.fi` (redstone of hopper,
  dispenser, dropper). A hopper of a saved vanilla world only starts ticking once something accessed it.
- `spawner_state.fi`, `spawner_nbt.fi`, `spawner_sync.fi`: the spawner record (no slots), its saved and network form, and how
  structures, saved chunks, chunk packets and spawn eggs reach it. It breeds in `mob/spawn/spawner.fi`; gate
  `tools/mc/server/mob_spawner_run.sh`. Dungeon (feature) spawners get no type yet: the generator does not report it.
- `fill_level.fi`: comparator output of a container; read by the comparators of `rs/`.

Callers: `menu/` (windows), `sv_block_kinds.fi` (block hooks), `sv_persist.fi` (save). Gates: `tools/mc/server/box_run.sh`,
`tools/mc/server/box_persist_run.sh` (restart).
- `brushable.fi`: suspicious sand and gravel, swept by `use/use_brush.fi` (gate: `tools/mc/server/world_run.sh ground`).
- `beacon.fi`: pyramid levels, open sky and effects of the beacon (gate: `tools/mc/server/stations_run.sh`).
