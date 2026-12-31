# lib/mc/quad

Textured parallelograms in world space, the one primitive for everything that is neither a block mesh nor a skinned box.
`quad_list` (records), `sheet` (sprite sheet from the user's pack), `stage` (both, for one client), `quad_raster` (CPU),
`xform` (pose stack transform), `box_model` (a textured entity model box as six quads).

All are drawn through `mc_backend.Backend.draw_quads`: CPU (`quad_raster`) and OpenGL (`lib/gpu/gl_quad.fi`).
The Vulkan back end has no quad pipeline yet and draws nothing.
Tests: `tests/2677_mc_quad_raster.fi`, `tests/2678_mc_box_model.fi`.
