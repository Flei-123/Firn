# lib/mc/client/entity_data

The packets that describe entities (set_entity_data, set_equipment, set_passengers, set_entity_link) into the entity store,
and passengers kept on their vehicle. Parsing lives in `lib/mc/entity_data`.

- Entry: `feature.install`, first in `cl_features.fi` (later features read what it stored); protocol 763 only.
- The own player is not in the store: `own_data(c)`.
- Tests: `tests/8000_mc_entity_data.fi`, gates `tools/mc/play/run_entity_{decor,states}.sh`.
