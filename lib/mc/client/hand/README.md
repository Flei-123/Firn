# lib/mc/client/hand

The game side of the first person hand. `feature` (install; skin, equip height, arm lag, per tick), `draw` (this frame's
quads of both hands, called by the three `cl_frame*` files after the world, with its own depth pass), `state`.

Drawn with `draw_quads`, so the Vulkan back end shows it only once it has a quad pipeline.
Gate: `tools/mc/play/run_fp_hand.sh`.
