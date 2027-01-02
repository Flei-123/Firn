# lib/mc/server/vibration

Game events that a mob can feel (vanilla VibrationSystem). `vibration.emit` asks every mob within 16 blocks; a species listens by
setting `Species.hears` (today only the warden).

- Entry points: `footsteps.player_stepped` (`vitals/movement.fi`), `vibration.emit_at_block` (`play/play_place.fi`, `vitals/dig/block_break.fi`).
- Not emitted yet: projectile landings, mob steps, item use, containers, doors. Wool between source and listener does not block.
- Gate: `tools/mc/server/mob_group_run.sh bot_mobwarden.cjs`.
