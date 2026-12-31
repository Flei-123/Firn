# mc/server/play

The interaction packets of a player: what a click on a block, an entity or a window turns into.

- Entry point: `play_packets.play_interact`, called by `sv_play.play_handle` for every packet the movement, chat and respawn handlers do not take.
- One file per action: `play_dig` (dig a block), `play_place` (use on a block), `play_entity` (click on an entity).
- `play_fields` reads packet fields, `play_reach` holds the interaction distances.

Gates: `tools/mc/server/rs_run.sh place|support`, `vitals_run.sh`, `box_run.sh`, `mob_run.sh`.
