# lib/mc/server/mob/illager

What raiders share: whom they hunt (`bands.fi`), spell casting (`casting.fi`), the evoker's spells (`evoker_spells.fi`) and the
vex's flight through walls (`vex_drive.fi`).

- Callers: `mob/species/{pillager,vindicator,evoker,vex,ravager}.fi`. Fangs are an entity of their own: `../../proj/proj_fangs.fi`.
- Gate: `tools/mc/server/mob_group_run.sh bot_mobillager.cjs` (against vanilla 1.20.1).
- Not simulated: ravager stun and roar (they need shield blocking), vindicator door breaking, the "Johnny" name.
