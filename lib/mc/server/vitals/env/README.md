# vitals/env
What the world does to a player's body.

- `probe.fi` answers what the player's box touches (fluids, fire, cactus, suffocating blocks, ...).
- `hazards.fi` runs once per tick per living player (from `vitals_phase.fi`): `fire.fi`, `air.fi`, freezing, contact damage, void.
- `glide.fi`: may a player glide on the elytra, its wear; asked by `vitals/movement.fi`, ticked by `hazards.fi`.
- `fall.fi` is fed by movement packets through `vitals/movement.fi`.

Gates: `tools/mc/server/vitals_run.sh damage` (falls) and `vitals_run.sh hazard` against vanilla 1.20.1.
