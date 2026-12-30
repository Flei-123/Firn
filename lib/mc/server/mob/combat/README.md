# lib/mc/server/mob/combat

The player's side of a fight: `player_attack.fi` (attack cooldown, weapon damage, critical hit, sweep, sprint knockback). Callers:
`play/play_entity.fi` for the click, `ent/ent_phase.fi` for `watch_hands`. The victim's side is `mob/mob_damage.fi`.

Gate: `tools/mc/server/mob_run.sh` checks one fully charged hit; cooldown, critical and sweep have no gate yet.
