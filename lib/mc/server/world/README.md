# world
- `blk_cache.fi`: loaded chunk columns (set associative). Only `sv_blocks.fi` uses it; everyone else reads and writes blocks through `sv_blocks`. It keeps the biomes of a column too and how high its blocks reach
  (`top_block_y`, the sky light), plus a note per section (see `section_facts`). Tests:
  `tests/6665_mc_ent_index.fi`, `tests/6666_mc_server_shortcuts.fi`.
- `block_light.fi`: the lamp light of one block, searched from there (no stored light map). The one lamp reading of the server: spawn rules use it directly, block rules through
  `rs_core.rs_lamp_light`. No search when no section in reach holds a lamp. `light_scratch.fi` is its working memory.
- `section_facts.fi`: whether a section holds randomly ticking blocks or lamps, remembered until a block is written there.
- `climate.fi`: rain, snow or nothing per biome, from the registry codec. Test: `tests/8320_mc_server_climate.fi`.
- `ray.fi`: first block or fluid a line hits, by outline shapes (buckets, item use).
- `postprocess.fi`: fluids and neighbour shapes of a freshly generated chunk (vanilla `postProcessGeneration`), once per chunk from `ent/ent_worldgen.fi`. Gate: `tools/mc/wgen/border/border_gate.sh`.
