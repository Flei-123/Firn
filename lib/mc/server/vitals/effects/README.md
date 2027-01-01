# lib/mc/server/vitals/effects

Status effects of every living entity (vanilla 1.20.1). There is ONE list (`effect_list.fi`, with vanilla's hidden effects) and one
set of rules (`effect_rules.fi`, `effect_colors.fi`); players and mobs only differ in what carries them.

- Entry points: `living_effects.fi` for any entity (hits, potions, arrows, commands); `effects.fi` for a player session (food,
  beacon, milk); mobs are run by `mob/mob_effects.fi`.
- Packets: `effect_fx.fi`. Saved: `effect_nbt.fi` (playerdata), `effect_record.fi` (player file of generated worlds), mobs in
  `mob/mob_persist.fi`. Ids and names: `effect_state.fi`.
- Gates: `tests/8520_mc_server_effect_list.fi`, `tools/mc/server/mob_group_run.sh bot_effects.cjs`,
  `tools/mc/server/mob_persist_run.sh bot_effects_persist.cjs`.

Not built: health boost raises the maximum health of mobs only, not of players.
