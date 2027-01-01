# session
Storage that grows with the number of connections; there is no built-in player limit (`max-players` is the only one).
- `slot_table.fi`: blocks of elements that never move; `sv_state.session_at`/`sessions_grow` sit on it.
- `slot_set.fi`: bit set of session slots, used for `Entity.track` (who sees an entity).
Callers: `sv_state.fi`, `ent/ent_table.fi`, `ent/ent_track.fi`, `vitals/viewers.fi`.
Test: `tests/8080_mc_session_slots.fi`.
