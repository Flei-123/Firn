# lib/gpu -- GL and Vulkan bindings, windows, GPU back ends

Bindings and windows: `gl33.fi`, `gl_ext.fi`, `glctx*.fi`, `glwindow*.fi`, `vk*.fi`, `spirv.fi`.
2D / scene layer: `gl_quad.fi`, `gl_scene.fi` (sky, entities, HUD, present), `gl_tex.fi`, `gl_skin.fi`, `glweb*.fi` (WebGL2).
Shaders: `*.glsl`; Vulkan versions in `vk_glsl/`, compiled SPIR-V in `spv/` (`bash tools/gpu/mkspv.sh`).

## Voxel back end (mc_backend for mcplay)
| file | what |
|---|---|
| `gl_mc.fi` | context, frame begin / end, the back end table |
| `gl_mc_pool.fi` | vertex / index pages, slots, uploads (`glpool.fi` = the free list) |
| `gl_mc_atlas.fi` | texture array |
| `gl_mc_model.fi` | block model program, quad sorting of translucent models |
| `gl_mc_list.fi` | draw lists compiled into runs and multi draw commands |
| `gl_mc_replay.fi` | per frame submission of a compiled list |
| `gl_mc_origin.fi` | section origins relative to an anchor (buffer texture) |

Rule: a picture that did not change costs no list building and no upload. Callers: `lib/mc/client/cl_frame_gl.fi`,
`lib/mc/mc_stream.fi` (through `lib/mc/mc_backend.fi`).

Gates: `tools/gpu/run.sh` (GL against the CPU rasterizer), `tools/gpu/list_gate.sh` (calls and bytes per frame),
`tools/gpu/vk/run.sh` and `vkmodel_run.sh` (Vulkan), `tests/2770_gpu_pool.fi`, `tests/3992_mc_gl_models.fi`,
`tests/7980_mc_quad_sort.fi`.

`gl_dialect` holds what differs between desktop GL and GLES; the Android side is `lib/@android/gpu/gl_dialect.fi`.
