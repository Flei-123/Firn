# lib/mc/entity_models

Which model and texture every mob type has, and how it is posed.

- `table.fi` (mob -> layers, variants), `pose.fi` (rows -> cubes in the world), `place.fi` (synced entity -> records, limbs).
- `data_*.fi` are generated from the client jar by `tools/mc/models/gen.sh`; edit `tools/mc/models/mobs.py`, not them.
- Callers: `lib/mc/mc_entity_draw.fi`, `lib/mc/client/mob_models`. Tests: `tests/5641_mc_emodel.fi`.
- `anim/`: model specific animations (wings, tentacles, keyframes); `data_anim.fi`, `data_names.fi` are generated too.
