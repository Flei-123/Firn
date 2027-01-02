# mob/hatch

Animals that start as a block (vanilla 1.20.1 `FrogspawnBlock`, `TurtleEggBlock`).

- `frogspawn.fi`: scheduled tick, 2 to 5 tadpoles. `turtle_egg.fi`: random ticks, two cracks, then the turtles.
  Both are bound in `sv_rs_host.rs_install`.
- `lay_spawn.fi`: the goal of a carrying frog (`species/frog.fi`).

Gate: `tools/mc/server/mob_group_run.sh bot_mobhatch.cjs`.
