# ent/vehicle/minecart
Minecarts (vanilla AbstractMinecart and its sorts). Shared shaking, breaking and storage are in `..`, riding in `../../ride`.
- `cart.fi`: entity kinds, tick, clicks, hits. `cart_types.fi`: the sorts. `cart_item.fi`: placing (`play/play_place.fi`).
- `cart_track.fi`: rail geometry; `cart_rail.fi`: the motion on a rail. `cart_push.fi`: carts and mobs meeting.
- `cart_furnace.fi`, `cart_tnt.fi`, `cart_hopper.fi`: what only one sort does.
- `cart_detect.fi`: the detector rail's view (`block/bk_rail_detector.fi`).
- Gates: `tools/mc/server/cart_run.sh`; chests and the TNT cart's blast: `cartcargo_run.sh`.
