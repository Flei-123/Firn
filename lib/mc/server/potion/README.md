# lib/mc/server/potion

Splash and lingering potions, the effect cloud and what a potion does to a living entity (vanilla 1.20.1). Brewing itself is in
`recipes/brewing.fi`.

- Entry points: `proj/proj_kinds.fi` registers `proj_potion` and `proj_cloud`; `potion_apply.affect` is also used by tipped arrows
  (`proj/proj_arrow.fi`). Thrown by `use/use_throw.fi` and `be/disp/shots.fi`.
- Records: `cloud_persist.fi` (a cloud in the entity file), `potion_record.fi` (a potion stack inside a record; arrows use it).
- Gates: `tools/mc/server/items_run.sh`, `mob_group_run.sh bot_effects.cjs`, `mob_persist_run.sh bot_effects_persist.cjs`.
