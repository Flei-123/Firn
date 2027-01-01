# lib/mc/client/glow

The glowing effect: a screen space outline in the team colour, visible through walls.

- Entry: `feature.install` (listed in `../cl_features.fi`); drawn in the `screen` hook, so CPU, GL and Vulkan share it.
- `mask.fi` silhouette and rim, `colour.fi` team colour.
- Gate: `tools/mc/play/run_glow.sh`.
