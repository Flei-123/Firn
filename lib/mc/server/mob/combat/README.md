# lib/mc/server/mob/combat

The player's side of a fight: `player_attack.fi` (attack cooldown, weapon damage, critical hit, sweep, sprint knockback). Callers:
`play/play_entity.fi` for the click, `play/play_packets.fi` for a swing of the arm, `ent/ent_phase.fi` for `watch_hands`. The victim's side is `mob/mob_damage.fi`.

Gates: `tools/mc/server/mobai_run.sh cooldown critical sweep knockback` against vanilla; `mob_run.sh` one fully charged hit.
