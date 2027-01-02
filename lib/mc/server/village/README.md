# lib/mc/server/village

The village bell (vanilla BellBlock, BellBlockEntity): swing, sound, villagers hearing it, raiders glowing after it resonates.

- Entry points: `bell.struck` (a click from `play/play_place.fi`, a projectile from `proj/proj_flight.fi`), `bell.ring` (redstone
  through `rs.ring`, villagers through `mob/villager/shelter.fi`), `bell.bells_phase` (each tick, from `ent/ent_phase.fi`).
- What villagers make of it lives with them: `mob/villager/shelter.fi` (hide, ring before a wave), `routine.fi` (gather at noon).
- Gate (against vanilla 1.20.1): `tools/mc/server/mob_group_run.sh bot_mobdoors.cjs`.
- Not simulated: the ring statistic, the particles a client draws from the block event.
