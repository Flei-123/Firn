# lib/mc/vk_draw -- pool storage and retained lists of the Vulkan voxel back end

| file | what |
|---|---|
| `vk_pool.fi` | shared vertex / index pages, deferred release, empty pages are destroyed |
| `vk_tables.fi` | texel buffers: vertex granule -> mesh slot, slot -> section origin |
| `vk_list.fi` | indirect buffers per frame in flight, draw of one pooled run |
| `vk_words.fi` | layout of the back end's mesh table |

Caller: `lib/mc/vk_mc.fi`. The command compiler is shared with GL (`lib/mc/draw/`).
Gates: `tools/gpu/list_vk_gate.sh`, `tools/gpu/vk/run.sh`, `tools/gpu/vk/vkmodel_run.sh`.
