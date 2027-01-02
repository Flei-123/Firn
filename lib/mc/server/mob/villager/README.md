# lib/mc/server/mob/villager

Professions, daily routine, gossip and trading of the villager. Hooked into the game by `mob/species/villager.fi`; the wandering trader
(`species/wandering_trader.fi`, spawned by `spawn/trader_spawn.fi`) trades through the same modules.

- `state.fi`: per villager data (`Mob.ext`) and its words in the saved record.
- `doors.fi`: opens doors on its way and shuts them behind; `shelter.fi`: hiding after a bell, ringing it before a raid wave.
- `routine.fi`: job site and bed claims, work, restock, sleep, level-up timer, gossip exchange; `jobs.fi`: the block search.
- `trading.fi`: levels, restocking, demand and special prices; `gossip.fi`: reputation.
- `merchant.fi` (open window), `deal.fi` (offer matching, payment). The window is `menu/types/merchant_menu.fi`, the offer
  list packet `v763/sv_trade_v763.fi` (777 has no merchant packet yet). Offers come from `mob/trade/`.

Gate: `tools/mc/server/mob_group_run.sh bot_mobvillager.cjs normal` (against vanilla 1.20.1).
