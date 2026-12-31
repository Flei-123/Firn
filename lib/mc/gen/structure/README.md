# mc.gen.structure

Vanilla 1.20.1 structures: which chunks start one, how its pieces are assembled, and the blocks they place.

## Flow

1. `st_ctx` (`struct_open`): loads structure sets, definitions, template pools, templates and processors from
   `<data_root>`, and registers every block state they can place. Must run before the feature tables are built.
2. Starts: `st_set`, `st_load`, `st_place` (random spread, exclusion zones), `st_rings` (strongholds),
   `st_start` (weighted choice, cache, references), `st_generate` and `st_jigsaw` (assembly), with
   `st_def` (with `st_portal_setup`), `st_biomes`, `st_world` (column heights), `st_pool`, `st_element`, `st_tpl`, `st_nbt`,
   `st_piece`, `st_free`, `st_rot`.
3. Terrain: `st_beard` adds the structure density in `wgdf_fill`.
4. Blocks: `st_apply` runs per decoration step, `st_stamp` writes a piece, `st_process` and `st_proc` are the
   template processors, `st_state` and `st_text` hold block states and their rotations.

`st_chunks` is what `mc.gen.wgdf_gen` calls. A server opens it with `gen_open_structures` and reads the chests and
residents of a chunk with `gen_chunk_contents` / `gen_content_name` (`mc.server.sv_gen`, `ent/ent_worldgen.fi`).

## Limits

- Ported: villages, pillager outpost (jigsaw), buried treasure, desert pyramid, jungle temple, swamp hut
  (`code/`), stronghold (`code/stronghold/`), mineshafts (`code/mineshaft/`), igloo, shipwreck, ocean ruin, ruined portal,
  nether fossil, end city with its ship (`tmpl/`), bastion remnant (jigsaw). The other structure types do not start and end
  the weighted draw.
- Missing: fortress (so a chunk that draws it stays empty), ocean monument, woodland mansion, ancient city (needs the
  `sculk_patch` feature), trail ruins (needs the `capped` processor and block entity modifiers).
- Archaeology loot of suspicious sand and gravel is not recorded, so brushing finds nothing.
- Stair, fence and wall connection rules exist twice: here (`tmpl/tp_connect`, `tp_wall`) and in the server (`block/bk_stairs`,
  `block/bk_connect`), which works on its own state table.
- Beardifier and placement run in the feature pipeline, so a world needs features to show structures.
- For jigsaw templates the `capped` processor and block entity modifiers are not supported; of the position predicates
  only `axis_aligned_linear_pos` is.
- A world with structures has the dimension's build height (256) in nether and end, so pieces above the noise height
  are kept. Without structures the output stays at the noise height (128), where vanilla features may reach higher.
- A template named by a pool but absent from the jar is empty, as in vanilla. Any other template or table that fails to
  load stops the world from opening and prints the table fill levels.
- The elytra of a ship sits in an item frame; the server has no item frame entity yet and only names it in its log.
- Residents of a kind the server has no mob for (villagers, golems, cats) are named in its log and not spawned.

## Data and gates

The data is extracted from the user's own jar (`tools/mc/wgen/extract_struct_data.sh`) and never committed.

- `tools/mc/wgen/structure_gate.sh`: which chunks may start a structure.
- `tools/mc/wgen/start_gate.sh`: starts, pieces, junctions and ring positions.
- `tools/mc/wgen/village_gate.sh`: generated village chunks block by block.
- `tools/mc/wgen/landmark_gate.sh`, `stronghold_gate.sh`, `template_gate.sh`, `ruined_portal_gate.sh`: the code-built and the template
  structures block by block.
- `tools/mc/wgen/nether_gate.sh`, `end_gate.sh`: bastions, fossils, nether portals and end cities block by block.
- `tools/mc/wgen/village_server_gate.sh`: the same village as the server delivers it, with its chests, against the real server.
