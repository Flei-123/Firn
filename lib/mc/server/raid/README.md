# lib/mc/server/raid

Raids and patrols (vanilla 1.20.1 Raid, Raids, PatrolSpawner).

- Entry points: `raids.raid_phase` (each tick, from `ent/ent_phase.fi`), `raider_death.died` (species hook of the raiders).
- `village.fi` what counts as a village, `waves.fi` who comes when, `spawn.fi` placing a wave, `raid_tick.fi` the course,
  `raid_bar.fi` the boss bar (`../boss/boss_bar.fi`), `banner.fi` the captain's mark, `patrol.fi` wandering patrols.
- `wave_gear.fi` enchanted weapons by omen and wave. Saving: `raid_persist.fi` the raids (`<entity file>.raids`),
  `raider_persist.fi` the raid a raider's record belongs to; it joins again when it is brought back.
- Gates (against vanilla 1.20.1): `tools/mc/server/mob_group_run.sh bot_mobraid.cjs`,
  `tools/mc/server/mob_persist_run.sh bot_mobraid_persist.cjs`.
- Doors: a raiding vindicator opens and breaks them (`../mob/ai/goal/doors.fi`). The bell: `../village/`.
- Not simulated: raiders do not celebrate, summoned raiders do not join a running raid. Mob gear is saved without item tags, so a restart strips the wave enchantments.
