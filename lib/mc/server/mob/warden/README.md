# lib/mc/server/mob/warden

Brain of the warden (vanilla 1.20.1 Warden, WardenAi, AngerManagement); the species record is `../species/warden.fi`.

- `brain.fi` picks the activity and keeps the clocks, `acts.fi` runs the timed ones (emerge, dig, roar, sniff), `fight.fi` melee and
  sonic boom, `hearing.fi` what a vibration does, `anger.fi` the suspects, `brain_rec.fi` the memories behind `Mob.ext`.
- Saved with the mob: the dig cooldown (`Mob.timer`). Anger, running behaviours and warnings are lost on restart.
- Gates: `tools/mc/server/mob_group_run.sh bot_mobwarden.cjs`, and the warden cases of `bot_mobmisc.cjs`.
