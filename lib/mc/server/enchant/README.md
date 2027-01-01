# enchant

The one place that knows what an enchantment does (1.20.1). Callers ask here instead of reading tags or naming enchantments.

- `registry.fi`: registry order, max levels, which ones loot can roll.
- `levels.fi`: the level on a stack, in a hand or summed over the armor.
- `effects.fi`: protection, weapon damage, sweeping, fortune-free numbers as pure functions.
- `data.fi` + generated `enchant_table.fi` (`tools/mc/server/stations/gen_enchant_data.sh`): rarity, cost windows,
  compatibility, what an item takes and what repairs it.
- `list.fi`: the enchantments of a stack as a list, and writing one back.
- `table_offers.fi`, `anvil_result.fi`, `grind_result.fi`: enchanting table, anvil and grindstone as the jar computes them.
  Gate: `tools/mc/server/stations/offers_run.sh`.
- `hits.fi`: fire aspect, punch and flame of arrows, thorns. `mending.fi`: experience into durability.
- `attach.fi`: writes an enchantment or a goat horn instrument onto a stack (1.20.1 NBT; a 777 process keeps the stack plain).

Callers: `vitals/damage.fi`, `vitals/dig/`, `mob/combat/player_attack.fi`, `mob/mob_loot.fi`, `item/wear.fi`, `ent/ent_drop.fi`,
`loot/chest_table.fi`. Gates: `tools/mc/server/enchant_test.fi` (`firnc --test`), `tools/mc/server/items_run.sh` (against vanilla).

Not simulated: binding curse, frost walker, soul speed, and everything of crossbow and trident (those items have no use yet).
- `walkers.fi`: frost walker and soul speed when a player enters a block (`vitals/movement.fi`).
