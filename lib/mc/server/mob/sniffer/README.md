# lib/mc/server/mob/sniffer

The sniffer's calm life (vanilla 1.20.1 SnifferAi); the species is `../species/sniffer.fi`.

- `brain.fi` runs scent, sniff, search, dig, rise and happy; `dig.fi` says where it may dig and drops the seed; `memory.fi` keeps
  the explored spots. Saved with the mob: the dig cooldown (`Mob.timer`), not the explored spots.
- Gate: `tools/mc/server/mob_group_run.sh bot_mobsniffer.cjs`.
