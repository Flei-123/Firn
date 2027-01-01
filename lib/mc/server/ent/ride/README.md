# ent/ride
Who sits on what: getting on and off, passenger packets, steering, saving.
- `ride.fi`: `mount`, `dismount`, `eject`, the tick that keeps passengers on their seats, uuid links of stored entities.
- `ride_table.fi`: the links of a dimension; link order is seat order. `ride_packets.fi`: `set_passengers`.
- `ride_logout.fi`: a vehicle leaves and returns with its only player.
- `ride_input.fi`: steering and `vehicle_move` (caller: `play/play_packets.fi`). `ride_persist.fi`: links in the entity file.
- A kind that can be ridden sets `seats`, `seat`, `leave`, `driven` in its `EntKind` (`ent/ent_kind.fi`).
- Gate: `tools/mc/server/boat_run.sh`.
