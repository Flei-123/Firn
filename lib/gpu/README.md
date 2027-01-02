# lib/gpu -- GL and Vulkan bindings, windows, GPU back ends

Bindings and windows: `gl33.fi`, `gl_ext.fi`, `glctx*.fi`, `glwindow*.fi`, `vk*.fi`, `spirv.fi`.
2D / scene layer: `gl_quad.fi`, `gl_scene.fi` (sky, entities, HUD, present), `gl_tex.fi`, `glweb*.fi` (WebGL2).
Shaders: `*.glsl`; Vulkan versions in `vk_glsl/`, compiled SPIR-V in `spv/` (`bash tools/gpu/mkspv.sh`).

## Voxel back end (mc_backend for mcplay)
| file | what |
|---|---|
| `gl_mc.fi` | back end state and constants |
| `gl_mc_open.fi` | context, programs and initial state of the back end |
| `gl_mc_stats.fi` | counters and read-outs for gates and F3 |
| `gl_mc_config.fi` | run time settings (draw mode, pages, filter, light, fog, culling) |
| `gl_mc_close.fi` | resize, shutdown, defragmentation and pool read-outs |
| `gl_mc_frame.fi` | frame begin, pass and fade state |
| `gl_mc_target.fi` | render target, MSAA resolve and camera read-outs |
| `gl_mc_draw.fi` | draw calls, frame end and the back end table |
| `gl_mc_occ.fi` | occlusion culling of the opaque list on the GPU, two passes per frame (`gl_mc_occ_{pyramid,cull}.glsl`; gate `tools/gpu/occ_gate.sh`; on by default, `MCPLAY_OCCLUSION=0` switches it off; on Windows needs the 4.3 context of `wgl.windows.fi`) |
| `gl_mc_cull.fi` | the opaque list culled on the card (frustum, face directions): compiled once with every section, `gl_mc_cull.glsl` writes the commands each frame; `MCPLAY_GPU_TERRAIN=0` switches it off (gate `tools/gpu/gpu_cull_gate.sh`) |
| `gl_mc_place.fi` | finds room for a mesh in a pool page (face buckets, model pages) |
| `gl_mc_upload.fi` | mesh upload and release, trailing empty pages are freed |
| `gl_mc_pool.fi` | vertex / index pages, slots, uploads (`glpool.fi` = the free list) |
| `gl_mc_atlas.fi` | texture array |
| `gl_mc_model.fi` | block model program, quad sorting of translucent models |
| `gl_mc_list.fi` | GL side of the shared command compiler (`lib/mc/draw/`) |
| `gl_mc_replay.fi` | per frame submission of a compiled list |
| `gl_mc_origin.fi` | section origins relative to an anchor (buffer texture) |

Rule: a picture that did not change costs no list building and no upload. Callers: `lib/mc/client/cl_frame_gl.fi`,
`lib/mc/mc_stream_frame.fi` (through `lib/mc/mc_backend.fi`).

Gates: `tools/gpu/run.sh` (GL against the CPU rasterizer), `tools/gpu/list_gate.sh` (calls and bytes per frame),
`tools/gpu/list_vk_gate.sh` (Vulkan pages and lists),
`tools/gpu/vk/run.sh` and `vkmodel_run.sh` (Vulkan), `tests/2770_gpu_pool.fi`, `tests/3992_mc_gl_models.fi`,
`tests/7980_mc_quad_sort.fi`.

`gl_dialect` holds what differs between desktop GL and GLES; the Android side is `lib/@android/gpu/gl_dialect.fi`.
