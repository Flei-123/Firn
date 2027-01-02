# tools/mc/server

Gates that run the same node bot against the real vanilla server and the Firn server and compare.

- Entry points: `run.sh` (protocol, join, commands, save, edits, redstone, inventory; stages in `stage_*.sh`), `run_cmd777.sh`,
  `rs_run.sh`, `box_run.sh`, `inv_run.sh`, `vitals_run.sh`, `mob_run.sh`, `mob_spawner_run.sh`, `mob_variants_run.sh` and `mob_spawn_run.sh` (through `mob_vs_vanilla.sh`), `ent_run.sh`, `perf_vs_vanilla.sh` (CPU per tick and per mob; `mob_perf.sh` is Firn alone;
  `mcsrv --profile N` prints CPU time per tick phase).
- CPU gates: `perf_vs_vanilla.sh` (warm vanilla, median of several windows, ~5 min), `perf_multi_bot.sh` (four players, checks for failures),
  shared parts in `perf_env.sh`, the bot `bot_mob_perf.cjs`.
- `cmd_subset.txt`: the commands the Firn server implements. Every command comparison (tree, tab complete) uses this one
  list (`execute` is missing on purpose: only some of its branches exist, see `tools/mc/dedi/console_run.sh`); add a command here when the server gains it (and to `tools/mc/cmd/gen_cmd_data.py`'s arguments).
- Run long gates through `/root/jarvis/bin/heavy`.

- `restart_pair.sh` + `record_kit.cjs`: vanilla and firnmc-server across a restart (`itemrec_run.sh`, `droprec_run.sh`, `firework_run.sh`, `special_run.sh`; `record_ages.py` reads the ages from the entity file).
