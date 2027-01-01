# lib/mc/vk_back

Internals of the Vulkan back end. Public entry points stay in `lib/mc/vk_mc.fi` (queries, settings, close, backend table),
`vkb_open` (open), `vkb_scene` (sky / tint / HUD) and `vkb_state` (`VkBackend`).

Layering, lower parts never import higher ones: state -> release / bind -> atlas / mesh / swapchain -> draw / frame / scene / read -> open -> vk_mc.

Tests: `tests/{3081,3150,3180,3181,3182,3220,3230,3993,4052,5521}_*.fi`, `tools/gpu/vk/run.sh`, `tools/gpu/list_vk_gate.sh`.
