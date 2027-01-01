# lib/mc/draw -- retained draw commands shared by the GPU back ends

| file | what |
|---|---|
| `draw_cmds.fi` | compiles a `mc_drawlist.DrawList` into runs and indirect commands (same layout in GL and Vulkan) |
| `draw_faces.fi` | which face direction buckets of a section can be seen |
| `draw_anchor.fi` | the anchor section origins are stored relative to |

Rule: nothing here talks to a graphics API. A picture that did not change costs no compile and no upload.
Callers: `lib/gpu/gl_mc_list.fi`, `lib/mc/vk_draw/vk_list.fi`. Gates: `tools/gpu/list_gate.sh`, `tools/gpu/list_vk_gate.sh`.
