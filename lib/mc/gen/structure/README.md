# mc.gen.structure

Vanilla 1.20.1 structures. So far only the placement layer: which chunks may start a structure.

- `st_set.fi`: structure set data types.
- `st_load.fi`: `load_sets(data_root, table)`, reads `<data_root>/structure_set/*.json`.
- `st_place.fi`: `is_structure_chunk` (random spread, frequency reduction, exclusion zones).

Not yet covered: concentric rings (strongholds), weighted structure choice, biome checks, pieces.
No server code calls this package yet.

The data is extracted from the user's own jar (`tools/mc/wgen/extract_struct_data.sh`) and never committed.
Gate: `tools/mc/wgen/structure_gate.sh` (compares against vanilla).
