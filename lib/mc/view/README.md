# lib/mc/view

Pure first person view math: step bobbing, hurt tilt, field of view factor, portal strength, fog colour blended over biomes (`fog_blend.fi`, used by `cl_dimension.fi`).

- Entry point: `view_fx.fi` (used by `lib/mc/client/cl_view_fx.fi` and `cl_overlays.fi`).
- Test: `tests/7983_mc_view_fx.fi`, `tests/7985_mc_fog_blend.fi`. Gate: `tools/mc/play/run_overlays.sh`.
