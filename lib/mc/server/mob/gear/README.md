# lib/mc/server/mob/gear

Equipment of mobs (vanilla 1.20.1 `Mob`): the six slots live in `mob_rec.Mob.gear`.

- `gear.fi`: read and write slots. Every write marks the record for the next equipment packet.
- `gear_spawn.fi`: armor and pickup rolls of a fresh mob. Caller: species `init` hooks.
- `gear_send.fi`: set_equipment packet. Callers: `mob_registry.fi` (`after_spawn`), `mob_tick.fi` (changes).
- `gear_stats.fi`: armor, weapon damage, helmet against the sun. Callers: `mob_damage.fi`, `mob_attack.fi`, `mob_environment.fi`.
- `gear_death.fi`: equipment drops and extra experience. Caller: `mob_damage.fi`.
- `gear_pickup.fi`: taking items off the ground. Caller: `mob_tick.fi`.

How much of it appears depends on `mob/difficulty.fi`. Gate: `tools/mc/server/mob_gear_run.sh`.

Missing: enchantments on spawned items, Halloween pumpkins; item tags are not saved, so tagged items are left lying.
