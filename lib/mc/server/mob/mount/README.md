# lib/mc/server/mob/mount

Mobs a player rides, on top of the ride layer (`../../ent/ride`). A species sets `seats`, `seat` and, when its rider steers it,
`steered`; while `steered` holds, `mob_tick` leaves the body to the client.

- `rider.fi` getting on, `steed.fi` horses, llamas, camels (taming, saddle), `stick_mount.fi` pig and strider.
- Gate: `tools/mc/server/mob_group_run.sh bot_mobride.cjs` (against vanilla 1.20.1).
- Not simulated: the horse inventory window (armor, chests), random horse attributes, horse jumps seen by others, camel dash
  and sitting, llama spit and caravans, the boost of the stick.
