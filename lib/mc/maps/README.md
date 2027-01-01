# lib/mc/maps — filled maps (data and picture)

- `map_palette.fi`: MapColor byte -> 0xAABBGGRR.
- `map_store.fi`: what the Map Data packet (1.20.1) told us, per map number.
- `map_marks.fi`: the decorations and their names as page quads (x right, y down, 128 = one map, negative z towards the eye).

Used by `lib/mc/client/maps/` (hand and item frames). Rules follow MapRenderer / MapColor / MapDecoration of 1.20.1.
Tests: `tests/8220_mc_map_store.fi`, gate `tools/mc/play/run_maps.sh`.
