# world
- `blk_cache.fi`: loaded chunk columns (set associative). Only `sv_blocks.fi` uses it; everyone else reads and writes blocks through `sv_blocks`. It keeps the biomes of a column too and how high its blocks reach
  (`top_block_y`, the sky light), plus a note per section that random ticks use to skip sections without tickable blocks. Tests:
  `tests/6665_mc_ent_index.fi`, `tests/6666_mc_server_shortcuts.fi`.
- `block_light.fi`: the lamp light of one block, searched from there (no stored light map). Used by the mob spawn rules.
- `ray.fi`: first block or fluid a line hits, by outline shapes (buckets, item use).
