# lib/mc/server/mob/species

One file per species, each exporting a function that returns its `mob_species.Species`: pig, cow, sheep, chicken, zombie,
skeleton, creeper, spider, villager, iron golem, cat and their relatives (wither skeleton, zombified piglin, endermite, mooshroom, ...).
`animal.fi` holds what farm animals share. A new species is a new file plus one line in `mob/mob_registry.fi`.

Villager professions and trading: `mob/villager/`.

Gate: `tools/mc/server/mob_run.sh` compares spawn metadata of the first five with vanilla, plus milking, shearing and hitting;
`mob_arms_run.sh` covers skeleton, creeper, spider, golem and villager. The cat has no gate of its own.
