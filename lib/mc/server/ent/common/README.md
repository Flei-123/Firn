# ent/common
Tags every entity can carry: NoGravity, Silent, CustomName(Visible), NoAI, Tags.
- `ent_extra.fi`: the record behind `Entity.extra`. `extra_nbt.fi`: /summon. `extra_meta.fi`: what clients see.
- `extra_persist.fi`: the tail of every entity record.
- `pose_persist.fi`: name, position, rotation and motion words of records (projectiles, dropped items, orbs).
Callers: `ent_table.fi`, `ent_track.fi`, `ent_record.fi`, `../sv_summon_nbt.fi`; each falling kind asks `gravity_of`.
Gate: `tools/mc/server/tags_run.sh` (against vanilla).
