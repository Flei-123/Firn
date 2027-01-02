# lib/mc/dedi

The wrapper of the dedicated server: `server.properties`, `eula.txt`, console, operator and ban lists, log, signals.
Entry point: `demos/firnmc-server/main.fi`.

- `dd_world.fi`: creates the world on first start (`level-name`, `level-seed`, `level-type`) through `lib/mc/worlds/wld_create`.
- `dd_cmds.fi` + `dd_cmd_{admin,whitelist,kit}.fi`: console lines run through the server's command tree
  (`lib/mc/server/sv_cmds`, source in `sv_cmd_source.fi`); the dedicated-only commands are registered here.
- `dd_eula.fi` + `dd_gamejar.fi`: the server jar is taken from the server folder or, with `eula=true`, fetched from Mojang
  through `lib/mc/assetfetch`.

Gates: `tools/mc/dedi/run.sh`, `tools/mc/server/serverjar_run.sh`, `tools/mc/dedi/world_new_run.sh`,
`tools/mc/dedi/console_run.sh`.
