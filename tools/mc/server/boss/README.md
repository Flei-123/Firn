# tools/mc/server/boss

Boss gates against vanilla 1.20.1: each scenario runs on both servers and every fact must match, followed by a
negative control.

- `dragon_run.sh` (`bot_dragon.cjs`): the ender dragon fight and a restart in the middle of it.
- `wither_run.sh` (`bot_wither.cjs`): the wither and a restart.
- `bot_say.cjs`: one operator command, for the play gate `tools/mc/play/run_bossbar.sh`.
- `boss_pair.sh` starts the server pair, `boss_kit.cjs` holds what both bots share.
