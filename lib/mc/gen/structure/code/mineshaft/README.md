# mc.gen.structure.code.mineshaft

Mineshafts, normal and badlands (vanilla `MineshaftStructure` and `MineshaftPieces`).

- Entry points: `ms_layout.mineshaft_start` (from `sc_starts`), `ms_build.mineshaft_build` (from `st_kit`).
- `ms_canvas` holds the piece helpers with the mineshaft's own replace rule, `ms_corridor` and `ms_rooms` the
  piece types, `ms_types` what a piece record means.
- Chest minecarts are recorded as loot at their rail; the spider spawner flag is per chunk (vanilla keeps it per
  piece, which depends on the order chunks are generated in).

Gate: `tools/mc/wgen/mineshaft_gate.sh`.
