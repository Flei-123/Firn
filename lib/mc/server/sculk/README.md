# lib/mc/server/sculk

The sculk shrieker: shrieks under a player's foot, counts the players' warnings and lets a warden emerge at the fourth one of a
natural (`can_summon`) shrieker.

- Entry points: `shrieker.stepped` (`vibration/footsteps.fi`), `shrieker.shrieker_bind` and `shrieker.respond` (`sv_rs_host.fi`).
- Warning levels live in the player's vitals and are not saved. Shriekers do not hear vibrations or sculk sensors yet.
- Gate: `tools/mc/server/mob_group_run.sh bot_mobwarden.cjs` (`emerges`, `artificialShrieker`).
