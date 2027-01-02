# lib/mc/client — the running game client

Everything `demos/mcplay/main.fi` needs between "connected" and "session ended". `cl_session.run_session` orders the steps of a session;
`cl_ctx.Ctx` is the state of one session and is passed to every function.

| Part | Files |
|---|---|
| State | `cl_ctx` (Ctx, end codes), `cl_state` (one field per feature), `cl_gfx` (textures, raster, back end choice) |
| Session | `cl_session` (order of steps), `cl_launch` (request, failure text), `cl_settings`, `cl_ctx_new`, `cl_setup` (assets), `cl_join` (login), `cl_display` (window, threads), `cl_loop` (frame loop), `cl_finish` + `cl_report` (end lines the gates read), `cl_free`, `cl_login`, `cl_log`, `cl_env` (environment) |
| Network | `cl_net` (one packet), `cl_world_net` (chunks, blocks), `cl_health`, `cl_net_reply` |
| Tick (20 Hz) | `cl_tick`, `cl_dig`, `cl_use`, `cl_options` |
| Picture | `cl_frame` (CPU), `cl_frame_gl`, `cl_frame_vk`, `cl_ents`, `cl_light`, `cl_stream`, `cl_hud`, `hud_pass/` (HUD order and change marker), `cl_shot` |
| Windows and input | `cl_window` (events, keys), `cl_chat`, `cl_inv_view`, `cl_cont_view`, `cl_trade`, `cl_creative`, `cl_ui_input`, `cl_screen` |
| Sound | `cl_audio_setup`, `cl_audio`; music, jukebox, ambience in `soundscape/` |
| Screens | `cl_beacon` (beacon window buttons), `cl_sign` (sign editor), `cl_bed` (Leave Bed) |
| Chat and HUD text | `cl_chat_setup` (chat types and language), `cl_link_confirm` (clicked web links), `stats/` (statistics window), `f3/` (F3 combinations, game mode switcher); teams in `lib/mc/mc_teams` |
| Operator windows | `gameblocks/` (command, structure, jigsaw block), widgets in `forms/`; `social/` (Social Interactions) |
| Movement features | `cl_dimension` (world change, Nether/End sky), `cl_riding` (vehicles, `lib/mc/ride`), `cl_elytra` (gliding, `lib/mc/motion`), `cl_push` (knockback, explosions) |
| Game rules on screen | `cl_border` (world border, `lib/mc/border`), `cl_abilities` (flying, spectator, camera), `cl_cooldown` (item cooldown), `cl_view_fx` (bobbing, hurt tilt, field of view, `lib/mc/view`), `cl_overlays` (pumpkin, spyglass, portal), `view_effects/` (nausea, darkness) |
| First person hand | `hand/` (geometry in `lib/mc/hand`) |
| Entities | `entity_data/` (metadata, equipment), `objects/` (models), `entity_decor/` (armour, items, flames, name tags, leash), `glow/` (outline), `player_pose/` (sleeping, elytra, riptide) |
| Scripted runs of the gates | `cl_scripts`, `cl_script_clicks`, `cl_script_cont` |

## Adding a feature

1. New file `cl_<feature>.fi` (more files or a sub folder when it grows) with its own state struct and
   `fn install(c: *mut cl_ctx.Ctx)`, which calls `cl_feature.features_add` with the hooks it needs:
   `open` (joined), `reset` (respawn or new dimension), `packet`, `tick`, `world` (3D, after the entities; the back end hides
   CPU / GL / Vulkan), `hud` (2D, under the open panel), `close`.
2. One field for its state in `cl_state.State`, one line in `cl_features.features_install`.
3. A window of its own goes through `cl_screen`: `screen_register` in `install`, `screen_open` / `screen_close` to switch.
   `cl_screen.panel_open` is the one question "does something take the keys?".

Do not add branches to `cl_net`, `cl_tick` or the three frame files for a new feature; if a hook is missing, add the hook.
Packets are named in `lib/mc/mc_sem.fi` (all play packets of 1.20.1 are there), fields are read with `mc_pkt_field`.

Tests: `tools/mc/play/*.sh` (list: `play.list`), all build `demos/mcplay/main.fi`.
The `run_screen_*.sh` gates share `screen_env.sh` (xdotool input, checks by the server's block data, `SCREEN_NEG=1` must FAIL).

Colour constants handed to the raster are `0xAABBGGRR` (red in the low byte), not ARGB.
