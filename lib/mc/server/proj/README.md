# lib/mc/server/proj

Flying things: arrows, tridents, snowballs and eggs, after vanilla 1.20.1. Each is an `ent_table.Entity` with a `proj_rec.Shot` in `data`.

- Entry points: `proj_launch.launch` (used by `use/use_bow.fi`, `use/use_crossbow.fi`, `use/use_throw.fi` and the skeleton), `proj_kinds.proj_kinds_bind`
  (called by `ent/ent_kinds.fi`).
- `proj_flight.fi` moves them and finds what they hit; `proj_arrow.fi`, `proj_trident.fi` and `proj_thrown.fi` say what a hit does;
  `proj_ground.fi` is what arrows and tridents share once they stick.
- A new projectile is a kind id in `proj_rec.fi`, its hooks in a file of its own and one block in `proj_kinds.fi`.
- Gates: `tools/mc/server/mob_arms_run.sh` (bow), `ranged_run.sh` (crossbow, trident, drowned), both against vanilla.

- `proj_fireball.fi`: ghast and blaze fireballs (`mob_group_run.sh bot_mobnether.cjs`).
- `proj_firework.fi`: firework rockets (on a block, crossbow, dispenser, elytra push), `firework_item.fi` reads their tag; not saved with the
  world. Gate: `tools/mc/server/firework_run.sh`.
- `proj_persist.fi`: arrows and tridents as records (`ent/ent_record.fi`); snowballs and eggs are not saved.

Potions in flight live in `../potion`. Not simulated: no critical particles beyond the metadata flag, victims are searched in the
whole entity table, a tipped arrow forgets its potion when saved.
