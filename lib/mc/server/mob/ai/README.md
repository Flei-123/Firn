# lib/mc/server/mob/ai

How a mob decides and steers, after vanilla 1.20.1: goal selectors (`selector.fi`), controls for moving, looking, jumping and turning
the body (`controls.fi`), walking a found path (`nav.fi`), perception (`sense.fi`), who picks a fight with or runs from whom (`foes.fi`). The record is `ai_state.Ai`, one per mob.

- Caller: `mob/mob_tick.fi`. Species add their goals in `mob/species/`.
- Goals live in `goal/`, one file per theme; a goal is a record of hooks built by a `..._goal()` function.
- `doors.fi`: which block is a wooden door, opening and shutting it (villagers, `goal/doors.fi`).
- Gate: the path search underneath has its own oracle (`tools/mc/server/path_oracle`). Goal choice and steering have no tick-exact gate.
