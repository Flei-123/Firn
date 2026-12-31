# lib/mc/worlds/ui — singleplayer screens

`wldui.wldui_frame` draws one frame of the current screen: world list (`wldui_list`), create + game rules (`wldui_create`),
edit + delete confirmation (`wldui_edit`); `wldui_state` holds what survives between frames.
Caller: `lib/mc/mc_menu_run.fi`. Gate: `tools/mc/menu/run_worlds.sh`.
