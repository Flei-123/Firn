# lib/mc/client/entity_decor

What hangs on entities besides their body: armour, held items, enchantment glint, glow outline, flames, name tags, leash.

- Entry: `feature.install` (listed in `cl_features.fi`), protocol 763 only.
- Inputs: `mc.entity_data` (what the server said) and `mc.quad.limb` (where the drawn body parts are; recorded by
  `mc_entity_draw` for skinned mobs and `mc_player_model` for other players).
- Gate: `tools/mc/play/run_entity_decor.sh [off|gl|vk]`.
- Limbs: every mob of `lib/mc/entity_models`; armour only on the humanoid ones. The outline does not show
  through walls, no leash knot model, no riptide swirl.
