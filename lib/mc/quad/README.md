# lib/mc/quad

Textured parallelograms in world space, the one primitive for everything that is neither a block mesh nor a skinned box.
`quad_list` (records), `sheet` (sprite sheet from the user's pack), `stage` (both, for one client), `quad_raster` (CPU).
The GPU sides are `lib/gpu/gl_quad.fi` and the Vulkan pipeline; all are reached through `mc_backend.Backend.draw_quads`.
Test: `tests/mc_quad_raster_test.fi`.
