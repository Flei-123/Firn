# lib/mc/worlds — single player worlds

World folders of mcplay: list, create, rename, delete, back up, and run one on the integrated server.

| File | Job |
|---|---|
| `wld_paths` | where `saves/` and `backups/` are |
| `wld_spec` | what a new world is asked to be (mode, type, seed, game rules) |
| `wld_create` | writes the folder of a new world (also used by firnmc-server, `lib/mc/dedi/dd_world`) |
| `wld_leveldat` | writes the vanilla `level.dat` and the server's rules file |
| `wld_info` | reads a world for the list; rename, last played |
| `wld_store` | list, create, delete, backup |
| `wld_filter` | the search of the world list |
| `wld_play` | starts / stops the integrated server (`lib/mc/server/sv_host`) for a world |
| `wld_icon` | the `icon.png` preview, written when a session ends |
| `ui/` | the menu screens |

Callers: `lib/mc/mc_menu_run.fi` (screens), `demos/mcplay/main.fi` (play). Gate: `tools/mc/menu/run_worlds.sh`.
