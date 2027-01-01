# session
Storage that grows with the number of connections; there is no built-in player limit (`max-players` is the only one).
- `slot_table.fi`: blocks of elements that never move; `sv_state.session_at`/`sessions_grow` sit on it.
- `slot_set.fi`: bit set of session slots, used for `Entity.track` (who sees an entity).
- `relay.fi`: encode and compress a packet once, replay the octets to many sessions (entity movement, metadata, collect).
  Only for packets that do not depend on the receiver. Chunk columns are cached the same way (`../column_cache.fi`).
Callers: `sv_state.fi`, `ent/ent_table.fi`, `ent/ent_track.fi`, `vitals/viewers.fi`.
Tests: `tests/8080_mc_session_slots.fi`, `tests/8181_mc_wire_replay.fi`, `tests/8182_mc_column_cache.fi`,
`tests/8180_mc_idle_wakes_all.fi`; gate `tools/mc/server/crowd_run.sh`.
