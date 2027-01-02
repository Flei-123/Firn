# vitals
Everything about a player's body: damage, death, hunger, effects, experience, weather.

- `damage.fi` `hurt_player(srv, s, kind, amount, attacker)` is the only way a player loses health. Entities reach it through `ent/ent_hurt.hurt_entity`
  (the player kind registers `hurt_player_entity`). Kinds: `damage_kind.fi`; each version maps them to its registry ids (`ServerVersion.damage_type_id`).
- `vitals_state.fi` is the per player record inside `Session.vit`; `gamerules.fi` the rule table inside the root `Server.rules`.
- `vitals_phase.fi` is the tick phase `vitals` (registered in `sv_host.fi`).
- `viewers.fi` sends one packet to a player and to those who track it.
- `hunger.fi` effort, eating and healing; `food_tick.fi` draining, natural healing and starving; `food_table.fi` what is edible
  (`use/use_food.fi` runs the meal); `effects/` status effects.
- `totem.fi` a held totem of undying stops the death (gate `tools/mc/server/totem_run.sh`).
- `death.fi`, `death_message.fi`, `kill_credit.fi`, `death_loot.fi`, `respawn.fi` dying and coming back; `xp/` experience and orbs.
- `spawn/` beds, respawn anchors and other clicks on blocks; `dig/` survival digging time; `world/` weather, daylight, sleep, lightning.
- `explosion/` blasts, TNT and what else they set off.

Gates against vanilla: `tools/mc/server/vitals_run.sh <damage|hazard|hunger|death|dig|world|blast>` (1.20.1) and
`tools/mc/server/vitals_run777.sh` (protocol 777: damage, hunger, eating, death, respawn). One at a time, through `bin/heavy`; a badly loaded
server shifts events between sections.
