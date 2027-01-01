# lib/mc/entity_models/anim

Model specific animations (vanilla `setupAnim` / `prepareMobModel` / keyframes): one family per function, the table of
families is `tools/mc/models/anims.py`.

- Entry: `registry.apply` (called per part row by `../pose.fi`). Inputs: `input.In` (synced metadata, client state
  `entity_data/motion.fi`).
- Keyframe tables `../data_anim.fi`, `../data_keys_*.fi` are generated from the client jar.
- Tests: `tests/8200_mc_mob_animations.fi`, gate `tools/mc/play/run_mob_anims.sh`.
