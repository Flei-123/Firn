# mc.gen.structure.code.monument

The ocean monument (vanilla OceanMonumentPieces). The structure is one piece; `mo_build` lays the rooms out again for
every chunk from the start's random, so no room list has to be stored.

Entry point: `mo_build.monument_build`, called by `mc.gen.structure.st_kit`. Start rule: `code/sc_starts.fi`.

- `mo_grid`, `mo_layout`: room graph and which rooms stand where.
- `mo_shell`, `mo_walls`: the building around the rooms. `mo_rooms_*`, `mo_doors`: the rooms.
- `mo_pen`: block states and box helpers.

Gate: `tools/mc/wgen/monument_gate.sh` (two monuments block by block with their elder guardians).
