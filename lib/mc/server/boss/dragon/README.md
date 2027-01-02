# server/boss/dragon

The ender dragon itself: flight graph, phases (`dg_air`, `dg_ground`), hit boxes, breath, damage and death.
State hangs off `Mob.ext`; the species record is `mob/species/ender_dragon.fi`, which calls `dg_brain.dragon_tick`.

Gate: `tools/mc/server/boss/dragon_run.sh`.
