# lib/mc/server/mob/trade

Trade offers. `trade_data.fi` is generated from the server classes by `tools/mcgen/trades/gen.sh` (do not edit), `roll.fi`
draws the offers of one level from a seed, `result_stack.fi` builds tagged results, `offer.fi` holds one offer and its price.
Caller: `mob/villager/trading.fi`. Treasure map trades yield nothing (no structure search yet).

Gate: `tools/mc/server/mob_group_run.sh bot_mobvillager.cjs normal`.
