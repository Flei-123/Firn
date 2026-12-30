# lib/mc/server/mob/species

One file per species, each exporting a function that returns its `mob_species.Species`: pig, cow, sheep, chicken, zombie.
`animal.fi` holds what farm animals share. A new species is a new file plus one line in `mob/mob_registry.fi`.

Gate: `tools/mc/server/mob_run.sh` compares spawn metadata of these five with vanilla, plus milking, shearing and hitting.
