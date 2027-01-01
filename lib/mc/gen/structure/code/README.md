# mc.gen.structure.code

Structures vanilla builds block by block in Java (no template files), ported piece by piece.

- `sc_starts`: where each starts (`findGenerationPoint`) and which piece boxes it gets. Called by `st_generate`.
- `sc_canvas`: the `StructurePiece` helpers (local coordinates, heading, boxes, columns, chests). `sc_palette`
  holds each structure's block states in every heading; `sc_ground` settles the temples onto the terrain.
- One module per structure: `sc_treasure`, `sc_hut`, `sc_jungle`, `sc_pyramid` (with `sc_pyramid_shell`,
  `sc_pyramid_states`), and the folders `stronghold/` and `fortress/`. `sc_growth` is what the two share for
  growing piece by piece; `mineshaft/` is the third folder. `st_kit` loads them and dispatches a piece by its `st_kinds` value.

Adding one: a kind in `st_kinds` (before the template kinds), its start in `sc_starts`, its module here, its entry in `st_kit`, the
structure name in `st_ctx.ENABLED` and in the oracles.

Gates: `tools/mc/wgen/start_gate.sh` (starts and boxes), `tools/mc/wgen/landmark_gate.sh` (blocks).

Where vanilla depends on the order chunks are decorated in (piece heights), we take the piece's first chunk and the
terrain before decoration.
