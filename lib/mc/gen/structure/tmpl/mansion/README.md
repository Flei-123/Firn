# mc.gen.structure.tmpl.mansion

The woodland mansion (vanilla WoodlandMansionPieces): a random floor plan becomes a list of template pieces.

Entry points: `mn_place.mansion_start` (from `tp_starts`), `mansion_build` and `mansion_foundation` (from `tp_kit`).

- `mn_grid`, `mn_floors`: floor plan, corridors and rooms.
- `mn_layout` drives `mn_walls`, `mn_roof`, `mn_interior`, `mn_rooms`; `mn_emit` makes the pieces.
- `mn_place`: start rule, mirrored states, data markers (chests, illagers, allays), cobblestone foundation.

Limit: an allay cage gets its one to three allays from its own position, not from vanilla's shared chunk random.

Gate: `tools/mc/wgen/mansion_gate.sh`.
