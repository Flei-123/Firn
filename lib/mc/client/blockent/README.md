# lib/mc/client/blockent

Blocks the game draws as entity models instead of cubes: chest (single, double, trapped, ender), bed, shulker box.

- Entry point: `feature.install` (listed in `cl_features.fi`). Only protocol 763; `MCPLAY_BLOCK_MODELS=0` and Vulkan (no quads there yet) keep the cubes.
- `kinds.fi` states with a model, taken out of the cube mesher (picking and collision keep their own tables).
- `scan.fi` finds them around the player; `lids.fi` follows block_action; `place.fi` reads state properties.
- `draw_*.fi` the models, on `lib/mc/quad/box_model.fi`; `pictures.fi` loads their textures from the user's jar.
- Gate: `tools/mc/play/run_block_models.sh [off|gl]`; unit test `tests/2678_mc_box_model.fi`.
- Missing: sign, banner, head, bell, books, beacon beam, conduit, end portal, spawner, campfire items, moving piston, pots.
