# tools/mc/server/stations

Checks and generators of the server's work windows.

- `../stations_run.sh`: the same bot (`../bot_stations.cjs`, cases in the `.cjs` files here) on vanilla 1.20.1 and Firn.
- `offers_run.sh`: enchanting table offers, `offers_probe.fi` against `OfferDump.java`.
- `gen_enchant_data.sh` + `EnchantDump.java`: writes `lib/mc/server/enchant/enchant_table.fi` from the user's jar.
- `gen_potion_data.sh` + `PotionDump.java`: writes `lib/mc/server/recipes/potion_table.fi` from the user's jar.
- `verify.cjs`: what the blocks do in the world (shelf power, anvil wear and its sounds, grindstone experience, brewing
  stand with hopper and comparator, instant potions).
- `loom.cjs`, `beacon.cjs`: the loom's patterns; pyramid levels, sky and effects of the beacon.
