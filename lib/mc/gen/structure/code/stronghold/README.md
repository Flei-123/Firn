# mc.gen.structure.code.stronghold

Vanilla `StrongholdPieces`: the maze of corridors and rooms under the ring positions, with the portal room that
leads to the End.

- Assembly: `sh_layout` (retries until a portal room exists), `sh_grow` (weights and limits), `sh_create` (boxes and
  per-piece draws), `sh_children` (doorways), `sh_types` (shared state).
- Blocks: `sh_build` dispatches to `sh_halls`, `sh_prison`, `sh_crossings`, `sh_library` and `sh_portal`; `sh_parts`
  holds the weathered walls and doorways, `sh_states` the palette.

A piece keeps its type in `element`, its entry door in `y`, the type's own flags in `x` and its depth in `z`.

Gates: `tools/mc/wgen/start_gate.sh` (pieces), `tools/mc/wgen/stronghold_gate.sh` (blocks).
