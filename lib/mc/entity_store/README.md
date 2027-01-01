# lib/mc/entity_store

The parts around the entity store `lib/mc/mc_entity.fi` (types, lookup, per frame smoothing).

- `packets.fi` (entry: `entity_on_packet`) -> `wire.fi` (field layouts), `apply.fi`, `player_info.fi`.
- `tab.fi` (hash table of the store), `text_dump.fi` (text form for tests).
- Callers: `lib/mc/client/cl_net.fi`, `demos/mcclient`. Tests: `tests/2760_mc_entity_basic.fi`, `3050`, `6510`.
