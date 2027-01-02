# mcplay vanilla main menu

- Shown by `startscreen_pick` when a vanilla pack is found (`MC_VANILLA != 0`, `MCPLAY_MENU != 0`); otherwise the old start form.
- Assets are read at run time from the launcher jar (`MC_VANILLA_JAR`) and the asset index (`MC_VANILLA_ASSETS`, `MC_VANILLA_INDEX`; the panorama lives in the index). Nothing from Mojang is in the repo.
- Client jars of 1.20.2+ have one file per GUI sprite; `lib/mc/gui_sheets` builds the old sheets from them. Gate: `run_sheets.sh`.
- Screens: title, multiplayer list (add / edit / delete / move / direct / join / refresh; up to 64 named entries, coloured descriptions; gate `run_serverlist.sh`, which also covers "Open to LAN"), singleplayer (below), realms notice, options.
- Server list rows show MOTD, online/max and latency from a status ping run on a 2-worker job pool (`lib/mc/mc_menu_ping.fi`, `mc_net.net_status_on`). Refresh and list edits re-ping once no ping is pending.
- Window pixels go through `mc_present.rgba_to_bgrx` (the raster is RGBA, X11/DIB want BGRX).

## Singleplayer

- Worlds are folders in `saves/` next to `mcplay.cfg` (`MCPLAY_GAME_DIR` overrides), each with a vanilla `level.dat` and `icon.png`; vanilla worlds copied there are listed and opened.
- "Create New World" also writes `firn_world.txt` + `firn_rules.nbt`: the integrated server (`lib/mc/server/sv_host`, in the client process) generates such a world itself and stores block changes in `firn_edits.bin`, not yet in region files.
- World types other than Superflat need the generator data (`MCPLAY_WORLDGEN` or `worldgen/1.20.1`, extracted from the user's server jar).
- Gate: `heavy bash tools/mc/menu/run_worlds.sh`.
- The client loads its resources before it connects (first start on a phone: about 20 s). Gate: `tools/mc/menu/run_connect_order.sh`.

## Gate

`heavy bash tools/mc/menu/run_menu.sh` (needs the jar and assets, java, Xvfb, xdotool, Pillow)

- A: `menu_dump` renders the title at 854x480, 640x360, 1280x720; `layout_check.py` compares button borders and the language icon with `widgets.png` from the jar (counter probe: a 1 px shifted layout must fail).
- B: Xvfb window: title layout, Multiplayer, Add Server, typed address, ping text drawn, select, Join Server against the official 1.20.1 server; cfg keeps the entry.
- C: Quit Game exits 0 without connecting.

## Options

The pages of the title menu and the pause menu are built from one table (`lib/mc/options/`, see its README). Listed pages: video, music and
sounds, controls (mouse, key binds), chat, accessibility, skin, online, language, telemetry, credits. Only options the client
acts on are shown; vanilla options without a counterpart here (graphics mode, clouds, view bobbing, entity distance, ...) are absent.
Gate: `tools/mc/menu/run_options.sh`.

## Chat links

clickEvent (run_command with a slash, suggest_command, copy_to_clipboard, open_url into the clipboard) and hoverEvent
tooltips: mc_text_event.fi (parsed), mc_chat_links.fi (per chat line), mc_chat_click.fi (hit test, tooltip),
client/cl_chat_click.fi (actions). Gate: tools/mc/menu/run_chatclick.sh, unit test tests/5952_mc_chat_click.fi.

## World list

The search box filters by name or folder (worlds/wld_filter.fi). Worlds made by the official 1.20.1 server open directly:
tools/mc/menu/run_vanillaworld.sh, unit test tests/5953_mc_world_filter.fi.
