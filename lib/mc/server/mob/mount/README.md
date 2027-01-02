# lib/mc/server/mob/mount

Mobs a player rides, on top of the ride layer (`../../ent/ride`). A species sets `seats`, `seat` (an offset from the mount) and,
when its rider steers it, `steered`; while `steered` holds, `mob_tick` leaves the body to the client and `vehicle_move` is accepted.

- `rider.fi` getting on, `steed.fi` horses, llamas, camels (taming, clicks), `stick_mount.fi` pig and strider.
- Inventory (`Species.pack` says what a species takes): `mount_inv.fi` the slots on `Mob.ext` and what they show,
  `mount_equip.fi` what goes in, `mount_open.fi` who may open it, `mount_persist.fi` the tail of the entity record.
  The window itself is `../../menu/types/mount_menu.fi`.
- Gates (against vanilla 1.20.1): `tools/mc/server/mob_group_run.sh bot_mobride.cjs`, `... bot_mobpack.cjs`,
  `tools/mc/server/mob_persist_run.sh bot_mobpack_persist.cjs`.
- Limit: a stored inventory has about 4 KB; items beyond that lose their tag (enchantments, name, contents), not themselves.
- Not simulated: random horse attributes, horse jumps seen by others, camel dash and sitting, llama spit and caravans, the boost
  of the stick.
