# ent/hanging
Item frames, glow item frames and paintings (vanilla HangingEntity).
- `hanging_rec.fi`: record (block, direction, size), position, box, spawn packet. A frame's item is `Entity.stack`, any item.
- `hanging_support.fi`: survives(). `hanging_break.fi`: hits, falling off, drops, sounds.
- `item_frame.fi`, `painting.fi`: the two sorts. `hanging_place.fi`: the items. `hanging_nbt.fi`: /summon tags.
- `hanging_persist.fi`: entity file record. `hanging_kinds.fi`: registration.
Callers: `play/play_place.fi`, `sv_cmd_summon.fi`, `ent_kinds.fi`, `ent_record.fi`, `be/be_blocks.fi` (comparator).
Gate: `tools/mc/server/frame_run.sh` (against vanilla).
