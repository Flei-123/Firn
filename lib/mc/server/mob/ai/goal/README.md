# lib/mc/server/mob/ai/goal

Reusable goals: `idle.fi` (float, wander, look), `flee.fi` (panic, keep away from a threat), `hunt.fi` (choose and attack a victim),
`herd.fi` (tempt, breed, follow a grown-up), `shoot.fi` (bow), `fuse.fi` (creeper), `leap.fi` (spider pounce), `home.fi`
(villager at night). Callers: the species files in `mob/species/`. No tick-exact gate; their randomness differs from vanilla.
