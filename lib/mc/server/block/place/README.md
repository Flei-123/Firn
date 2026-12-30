# block/place

One right click with a block item, in the order of vanilla `BlockItem.place`. Entry point: `pl_run.place_click`, called by
`sv_dig.handle_place`.

- `pl_ctx.fi`: what the click knows (cell, face, point, look directions, sneaking, operator).
- `pl_hooks.fi`: asks the block's kind for its state, support, replaceability and second half.
- `pl_obstruct.fi`: no block inside a player or an entity that blocks building.
- `pl_run.fi`: cell choice, scaffolding reach, floor or wall variant, checks, write.

Gate: `tools/mc/server/rs_run.sh place`.
