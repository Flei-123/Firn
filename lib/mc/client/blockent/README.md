# lib/mc/client/blockent

The block entity data of the loaded world and the blocks the game draws as entity models: chest, ender chest, shulker box,
bed, signs and hanging signs with text, banners, heads, decorated pot, end portal and gateway, conduit shell, and on top of
block models: bell, books of lectern and enchanting table, campfire food, beacon beam, structure block outline.

- `store.fi` the data by position, filled by `store_feature.fi` from chunk packets and Block Entity Data. The only store:
  the sign editor reads it too. Only protocol 763 and newer chunk formats carry data in the chunk.
- `feature.fi` the models (listed in `cl_features.fi`). Only protocol 763; `MCPLAY_BLOCK_MODELS=0` keeps the cubes.
- `kinds.fi` states with a model; those below `K_ADDON` are taken out of the cube mesher (picking keeps its own tables).
- `scan.fi` finds them around the player; `place.fi` dispatches to `*_place.fi`, which use `draw_*.fi`.
- `cache.fi` keeps the quads of still models between frames; `moving.fi`, `beams.fi` and open lids are posed per frame.
- `pictures.fi`, `banner_picture.fi` load and compose textures from the user's jar.
- `item_models.fi` the same models as items, for inventory icons and the first person hand (hook of `mc_item_icon`).
- Gates: `tools/mc/play/run_{block_models,sign_models,entity_models,screen_sign_chunk,item_icons}.sh`; `tests/2678_mc_box_model.fi`.
- Missing: owner skins on player heads, spawner contents, moving piston, conduit cage, the portal's star field layers,
  the models on items held by entities or on the ground, banner and shield patterns of an item.
