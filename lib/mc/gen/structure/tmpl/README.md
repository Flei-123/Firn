# mc.gen.structure.tmpl

Structures vanilla places from templates but steers from Java: the start chooses templates, the piece then settles
onto the ground and runs vanilla's processors.

- `tp_starts` / `tp_kit`: dispatch by `st_kinds` value; `tp_kit` also loads everything at start-up.
- `tp_place`: `StructureTemplate.placeInWorld` (rotation around a pivot, waterlogging, container seeds, entities).
- `tp_shapes` (with `tp_connect`, `tp_wall`, `tp_variants`, `tp_edges`): the neighbour updates after placing: water running in, stair
  corners, fences, walls (the rules in `mc/blockrules`, shared with the server), snowy ground, plants losing their ground. `tp_variants` registers every possible shape up front because placement runs on
  several threads and may not register states.
- One module per structure: `tp_igloo`, `tp_shipwreck`, `tp_ruin_start` + `tp_ruin_build` (ocean ruins).
- Ruined portals: `tp_portal_start`, `tp_portal_build`, the processors in `tp_portal_rules`, the netherrack and vine
  spread in `tp_portal_spread`, up-front state registration in `tp_portal_states`, piece flags in `tp_portal_flags`.

Adding one: a kind in `st_kinds` (template kinds come last), its start in `tp_starts`, its build in `tp_kit`, the
structure name in `st_ctx.ENABLED` and in the oracles.

Gates: `tools/mc/wgen/start_gate.sh` (starts and boxes), `tools/mc/wgen/template_gate.sh` and
`ruined_portal_gate.sh` (blocks).
