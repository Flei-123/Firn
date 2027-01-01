# block/tool
Hoe, axe, shovel and bone meal on a block. `bt_use.tool_use` is called by `play/play_place.fi`; the item's class comes from
`mc_bdata` (`bd_item_kind`), the block conversions from its link tables. Gate: `tools/mc/server/rs_run.sh tick`.

Bone meal: `bt_bonemeal.fi` (crops, saplings, dispatch), `bt_bonemeal_plants.fi` (single plants), `bt_bonemeal_spread.fi` (grass,
moss, nylium, netherrack, water). Moss and nylium need the worldgen data directory. Gate: `tools/mc/server/world_run.sh ground`.
