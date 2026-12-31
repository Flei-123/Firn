# mob/path
Path finding of walkers, a port of vanilla 1.20.1 `WalkNodeEvaluator` + `PathFinder`. Knows nothing about the server: it reads blocks through `PathWorld`.
- `path_types.fi` kinds and costs, `path_blocks.fi` kind of one cell, `path_eval.fi` steps from a cell, `path_find.fi` A*, `path_nodes.fi` node pool and heap, `path_kind_cache.fi` body types one search has judged.
- Caller: `mob/ai` (navigation).
- Gate: `tools/mc/server/path_oracle/run.sh` compares paths and neighbour lists with the real classes on random grids; `tests/6666_mc_server_shortcuts.fi` checks the cache.
- Not ported: swimming and flying evaluators, amphibious walkers.
