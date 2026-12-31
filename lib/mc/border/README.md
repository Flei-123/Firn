# lib/mc/border

World border math without a client: size lerp, distance, warning, field colour, wall clamp.

- Entry point: `border.fi` (used by `lib/mc/client/cl_border.fi`, which owns packets and drawing).
- Test: `tests/7982_mc_world_border.fi`. Gate: `tools/mc/play/run_border.sh`.
