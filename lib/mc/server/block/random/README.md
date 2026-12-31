# block/random
Random ticks (vanilla `ServerLevel.tickChunk`). `rt_run.random_phase` runs from `sv_rs_host.redstone_phase` after the scheduled
ticks; `rt_bind.random_bind` fills the registry from `sv_block_kinds.fi`.

| File | Content |
|---|---|
| `rt_run.fi` | which chunks and positions tick (`randomTickSpeed` per 16^3 section, players within 128 blocks) |
| `rt_registry.fi` | block family -> handler |
| `rt_crop.fi` | crops, stems, farmland, nether wart, sweet berries |
| `rt_sapling.fi` | saplings, mangrove propagules (the tree comes from the `Rs.grow_tree` hook, `server/grow`) |
| `rt_spread.fi`, `rt_vine.fi` | grass, mycelium, mushrooms, vines |
| `rt_plant.fi` | sugar cane, cactus |
| `rt_shoot.fi` | kelp, cave, weeping and twisting vines (also their bone meal) |
| `rt_bamboo.fi` | bamboo (also its bone meal) |
| `rt_mineral.fi` | budding amethyst, copper oxidation |
| `rt_melt.fi` | ice, snow layers, leaf decay |
| `rt_light.fi` | the light readings of the growth rules (approximated, there is no light engine) |

Sections without tickable blocks are skipped, their random numbers are still used up (`rs_core.rs_skip`).

Gate: `tools/mc/server/rs_run.sh tick` (against vanilla 1.20.1).
