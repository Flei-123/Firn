# world
- `blk_cache.fi`: loaded chunk columns (set associative). Only `sv_blocks.fi` uses it; everyone else reads and writes blocks through `sv_blocks`.
- `ray.fi`: first block or fluid a line hits, by outline shapes (buckets, item use).
