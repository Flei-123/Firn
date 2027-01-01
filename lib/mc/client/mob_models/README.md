# lib/mc/client/mob_models

Draws the mobs as textured models. `mc_entity_draw` poses them (geometry: `lib/mc/entity_models`), this feature turns the
part records into quads, so CPU, GL and Vulkan share one path.

- Entry: `feature.install` (listed in `cl_features.fi`, after `cl_quads`, before the entity decor).
- Gates: `tools/mc/play/run_mob_models.sh` (every mob type), `run_skins.sh`.
