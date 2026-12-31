# vitals/effects

Status effects of players. Effect ids are those of 1.20.1.

* `effect_state.fi` -- ids, registry names, level lookup (read by everything that an effect changes).
* `effects.fi` -- give, remove, clear and the per tick work (called by `../vitals_phase.fi`, `/effect`, `use/use_food.fi`).
* `effect_fx.fi` -- the effect packets and the walking speed attribute.

Tests: `tools/mc/server/vitals_run.sh hunger` (against vanilla 1.20.1).
