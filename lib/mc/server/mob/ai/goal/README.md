# lib/mc/server/mob/ai/goal

Reusable goals: `idle.fi` (float, wander, look), `flee.fi` (panic), `hunt.fi` (choose and attack a victim), `herd.fi` (tempt, breed,
follow a grown-up). Callers: the species files in `mob/species/`. No tick-exact gate; their randomness differs from vanilla.
