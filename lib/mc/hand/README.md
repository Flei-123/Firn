# lib/mc/hand

The first person hand of 1.20.1 as pure geometry: `pose` (ItemInHandRenderer transforms), `mesh` (held item quads from the
user's models; `extrude` for flat sprites, code drawn models through `mc_item_icon.icons_entity_quads`), `arm` (player model arm), `emit` (view frame, 70 degree view, entity light),
`item_use` (use animation and attack speed per item), `default_skin` (DefaultPlayerSkin).

Caller: `lib/mc/client/hand/`. Item model files are read by `lib/mc/mc_item_model.fi` (shared with the GUI icons).
Tests: `tests/7981_mc_fp_hand.fi`, gate `tools/mc/play/run_fp_hand.sh`.
