# world
- `blk_cache.fi`: loaded chunk columns (set associative). Only `sv_blocks.fi` uses it; everyone else reads and writes blocks through `sv_blocks`. It keeps the biomes of a column too and how high its blocks reach
  (`top_block_y`, the sky light). Test: `tests/6665_mc_ent_index.fi`.
- `block_light.fi`: the lamp light of one block, searched from there (no stored light map). Used by the mob spawn rules.
- `ray.fi`: first block or fluid a line hits, by outline shapes (buckets, item use).
