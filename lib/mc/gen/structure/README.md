# mc.gen.structure

Vanilla 1.20.1 structures: which chunks start one, how its pieces are assembled, and the blocks they place.

## Flow

1. `st_ctx` (`struct_open`): loads structure sets, definitions, template pools, templates and processors from
   `<data_root>`, and registers every block state they can place. Must run before the feature tables are built.
2. Starts: `st_set`, `st_load`, `st_place` (random spread, exclusion zones), `st_rings` (strongholds),
   `st_start` (weighted choice, cache, references), `st_generate` and `st_jigsaw` (assembly), with
   `st_def`, `st_biomes`, `st_world` (column heights), `st_pool`, `st_element`, `st_tpl`, `st_nbt`,
   `st_piece`, `st_free`, `st_rot`.
3. Terrain: `st_beard` adds the structure density in `wgdf_fill`.
4. Blocks: `st_apply` runs per decoration step, `st_stamp` writes a piece, `st_process` and `st_proc` are the
   template processors, `st_state` and `st_text` hold block states and their rotations.

`st_chunks` is what `mc.gen.wgdf_gen` calls (`gen_open_structures`, `gen_chunk_loot`, `gen_loot_table`).

## Limits

- Only the five villages and the pillager outpost start; other structure types end the weighted draw.
- Beardifier and placement run in the feature pipeline, so a world needs features to show structures.
- The `capped` processor, position predicates and block entity modifiers are not supported.
- Template entities (villagers, golems, cats) are loaded but not offered to the caller.

## Data and gates

The data is extracted from the user's own jar (`tools/mc/wgen/extract_struct_data.sh`) and never committed.

- `tools/mc/wgen/structure_gate.sh`: which chunks may start a structure.
- `tools/mc/wgen/start_gate.sh`: starts, pieces, junctions and ring positions.
- `tools/mc/wgen/village_gate.sh`: generated village chunks block by block.
