# lib/mc/client/objects

Entities that are objects rather than mobs, drawn as textured models: minecarts (with cargo), boats, armour stands (posed),
arrows, trident, thrown items, code models (fangs, shulker bullet, spit, wither skull, leash knot, fishing bobber), dropped stacks, falling blocks, TNT, end crystal, item frames (with framed maps), paintings,
experience orbs. Mobs are `lib/mc/client/mob_models`.

- Entry: `feature.install` (listed in `cl_features.fi`). `MCPLAY_OBJECT_MODELS=0` keeps the placeholder boxes.
- A new kind: a line in `kinds.fi`, a branch in `draw.fi`, the drawer in a `draw_*.fi`. Items and block states go through
  `model_cache.fi`.
- Gates: `tools/mc/play/run_entity_objects.sh [off|gl|vk]`, `run_objects.sh`.
- Missing: cargo of chest minecarts (chests are no block model), firework trail, map pixels, crystal beam, shulker bullet glow.
