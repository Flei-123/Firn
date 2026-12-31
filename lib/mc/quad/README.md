# lib/mc/quad

Textured parallelograms in world space, the one primitive for everything that is neither a block mesh nor a skinned box.
`quad_list` (records), `sheet` (sprite sheet from the user's pack), `stage` (both, for one client), `quad_raster` (CPU),
`xform` (pose stack transform), `box_model` (a textured entity model box as six quads).

All are drawn through `mc_backend.Backend.draw_quads`: CPU (`quad_raster`), OpenGL (`lib/gpu/gl_quad.fi`) and Vulkan
(`lib/gpu/vk_quad.fi`, shaders `lib/gpu/vk_glsl/quad_*.glsl`, built by `tools/gpu/mkspv.sh`).
Tests: `tests/2677_mc_quad_raster.fi`, `tests/2678_mc_box_model.fi`.
