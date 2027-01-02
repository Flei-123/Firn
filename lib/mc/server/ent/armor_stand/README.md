# ent/armor_stand
- `stand_rec.fi`: record (equipment in wire order, flags, pose). `stand.fi`: the kind (falling, metadata).
- `stand_use.fi`: dressing and undressing. `stand_hurt.fi`: breaking and drops. `stand_place.fi`: the item.
- `stand_nbt.fi`: /summon tags. `stand_persist.fi`: entity file record.
Callers: `ent_kinds.fi`, `play/play_place.fi`, `sv_cmd_summon.fi`, `ent_record.fi`.
Gate: `tools/mc/server/stand_run.sh` (against vanilla).
