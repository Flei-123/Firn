# lib/mc/blockrules

Block shape rules that the world generator (texts, `gen/structure/tmpl`) and the server (state ids, `server/block`) share, so that a
generated block and a placed one cannot disagree.

- `connect_rules.fi`: arms of fences, panes and walls, the wall post. Used by `tp_connect.fi`, `tp_wall.fi`, `bk_connect.fi`, `bk_wall.fi`.
- `stair_rules.fi`: stair corners. Used by `tp_connect.fi` and `bk_stairs.fi`.
- Gates: `tests/8521_mc_blockrules.fi`, `tools/mc/wgen/{template,village,stronghold}_gate.sh`, `tools/mc/server/rs_run.sh place`.
