# mc.gen.structure.code.fortress

The Nether fortress (vanilla `NetherFortressPieces`).

- Assembly: `fo_layout` (start and height), `fo_create` (weighted pick, dead ends), `fo_children` (doorways),
  `fo_types` (boxes and weights). Called by `code.sc_starts`.
- Blocks: `fo_build` dispatches to `fo_bridge`, `fo_rooms`, `fo_keep` and `fo_corridors`; `fo_parts` and
  `fo_states` hold the shared shapes and block states. Called by `st_kit`.

Gates: `tools/mc/wgen/start_gate.sh` (starts and boxes), `tools/mc/wgen/nether_gate.sh` (blocks, chests, spawners).
