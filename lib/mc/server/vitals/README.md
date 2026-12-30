# vitals
Everything about a player's body: damage, death, hunger, effects, experience, weather.

- `damage.fi` `hurt_player(srv, s, kind, amount, attacker)` is the only way a player loses health. Entities reach it through `ent/ent_hurt.hurt_entity`
  (the player kind registers `hurt_player_entity`). Kinds: `damage_kind.fi`; each version maps them to its registry ids (`ServerVersion.damage_type_id`).
- `vitals_state.fi` is the per player record inside `Session.vit`; `gamerules.fi` the rule table inside the root `Server.rules`.
- `vitals_phase.fi` is the tick phase `vitals` (registered in `sv_host.fi`).
- `viewers.fi` sends one packet to a player and to those who track it.
- `hunger.fi` effort, eating and healing; `food_tick.fi` draining, natural healing and starving; `food_table.fi` what is edible
  (`use/use_food.fi` runs the meal); `effects/` status effects.
