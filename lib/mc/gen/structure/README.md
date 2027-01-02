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
4. Blocks: `st_apply` runs per decoration step, `st_stamp` writes a piece, `st_cell`, `st_process`, `st_capped` and
   `st_proc` are the template processors, `st_contents` is what a chunk gets besides blocks, `st_state` and `st_text` hold block states and their rotations.

`st_overrides` holds the `spawn_overrides` of the definitions and `st_areas` the boxes of a chunk where they apply
(server: `mob/spawn/spawn_structure.fi`).

`st_chunks` is what `mc.gen.wgdf_gen` calls. A server opens it with `gen_open_structures` and reads the chests and
residents of a chunk with `gen_chunk_contents` / `gen_content_name` (`mc.server.sv_gen`, `ent/ent_worldgen.fi`).

## Limits

- Ported: villages, pillager outpost (jigsaw), buried treasure, desert pyramid, jungle temple, swamp hut
  (`code/`), stronghold (`code/stronghold/`), Nether fortress (`code/fortress/`), trail ruins (jigsaw), mineshafts (`code/mineshaft/`), igloo, shipwreck, ocean ruin, ruined portal,
  ocean monument (`code/monument/`), woodland mansion (`tmpl/mansion/`), nether fossil, end city with its ship (`tmpl/`), bastion remnant (jigsaw). The other structure types do not start and end
  the weighted draw.
- All structure types of vanilla 1.20.1 are ported. The ancient city places sculk through the `sculk_patch`
  feature (`../wgft_sculk*.fi`); gate `tools/mc/wgen/ancient_city_gate.sh`. The `sculk_vein` and `glow_lichen` biome
  features are `../wgft_multiface.fi`; gate `tools/mc/wgen/multiface_gate.sh`.
- Vanilla rechecks marked blocks once a chunk is complete (`markPosForPostprocessing`). The generator keeps the states
  as placed, which is what the block gates compare; it reports the marks (`st_marks.fi`) and the server applies them
  (`mc/server/world/postprocess.fi`).
- Archaeology loot is recorded, but the server has no brushing yet.
- Stair, fence and wall connection rules exist twice: here (`tmpl/tp_connect`, `tp_wall`) and in the server (`block/bk_stairs`,
  `block/bk_connect`), which works on its own state table.
- Beardifier and placement run in the feature pipeline, so a world needs features to show structures.
- Of the block entity modifiers only `append_loot` is supported (inside `capped`), of the position predicates only
  `axis_aligned_linear_pos`.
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
- `tools/mc/wgen/nether_gate.sh`, `end_gate.sh`: bastions, fortresses, fossils, nether portals and end cities block by
  block.
- `tools/mc/wgen/monument_gate.sh`: ocean monuments with their elder guardians.
- `tools/mc/wgen/mansion_gate.sh`: a woodland mansion with chests and residents.
- `tools/mc/wgen/trail_ruins_gate.sh`: trail ruins with their archaeology loot.
- `tools/mc/wgen/village_server_gate.sh`: the same village as the server delivers it, with its chests, against the real server.
