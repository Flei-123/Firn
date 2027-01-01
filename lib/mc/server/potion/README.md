# lib/mc/server/potion

Splash and lingering potions, the effect cloud and what a potion does to a living entity (vanilla 1.20.1). Brewing itself is in
`recipes/brewing.fi`.

- Entry points: `proj/proj_kinds.fi` registers `proj_potion` and `proj_cloud`; `potion_apply.affect` is also used by tipped arrows
  (`proj/proj_arrow.fi`). Thrown by `use/use_throw.fi` and `be/disp/shots.fi`.
- Gate: `tools/mc/server/items_run.sh` (same bot against vanilla).

Not simulated: mobs only take instant effects; clouds are not saved.
