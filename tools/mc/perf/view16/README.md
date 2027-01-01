# View distance 16 benchmark (Windows)

Frame rate of mcplay at three fixed places (village, mountain, coast) with a full turn at each, against a vanilla
1.20.1 server, measured by PresentMon.

- `server.sh <dir> <password>`: the server, on the machine that hosts it (loopback; reached over the tailnet).
- `series.ps1 -Runs "old gl 16 a,new gl 16 a" -ServerHost <ip> -RconPassword <pw>`: runs on the Windows PC. Needs
  `C:\mchz\<client>\mcplay-bench.exe`, `C:\mchz\client-1.20.1.jar` (the user's own jar, never in the repo) and
  `C:\mchz\PresentMon.exe`. Copy all files of this folder to one folder there.
- `run.ps1`: one run (helpers: `rcon.ps1`, `window.ps1`, `world.ps1`).
- `summarize.ps1`: one line per run and spot.

Rules: a run counts only when the log has no `INVALID` line and `vis`/`tris` match between the builds compared.
`world.ps1` waits for the full view instead of a fixed time; a fixed time measured partial worlds.
Use at least three runs per build.
