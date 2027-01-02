# lib/mc/server/raid

Raids and patrols (vanilla 1.20.1 Raid, Raids, PatrolSpawner).

- Entry points: `raids.raid_phase` (each tick, from `ent/ent_phase.fi`), `raider_death.died` (species hook of the raiders).
- `village.fi` what counts as a village, `waves.fi` who comes when, `spawn.fi` placing a wave, `raid_tick.fi` the course,
  `raid_bar.fi` the boss bar (`../boss/boss_bar.fi`), `banner.fi` the captain's mark, `patrol.fi` wandering patrols.
- Gate: `tools/mc/server/mob_group_run.sh bot_mobraid.cjs` (against vanilla 1.20.1).
- Not simulated: raids are not saved (a restart ends them), raiders break no doors, ring no bells and do not celebrate,
  the raid enchantments of wave equipment.
