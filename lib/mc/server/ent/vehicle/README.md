# ent/vehicle
Boats and minecarts. Riding itself is in `../ride`.
- `vehicle.fi`: what they share (shaking, breaking, drops); `vehicle_rec.fi`: their state behind `Entity.data`.
- `boat/`: kinds (`boat.fi`), unsteered physics (`boat_physics.fi`), placing (`boat_item.fi`), woods (`boat_types.fi`).
- `vehicle_persist.fi`: records of the entity file; `vehicle_kinds.fi`: registration.
- Chest window: `../../menu/types/entity_box.fi`.
- Gate: `tools/mc/server/boat_run.sh`.
