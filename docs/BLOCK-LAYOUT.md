# Block layout (x86-64), roadmap r1698

Where the blocks of a function stand in the emitted code decides how many jumps the hot path takes.
`compiler/src/blockorder/` computes that order without a profile; `regalloc.rs` only asks it
(`blockorder::order`) and keeps the old trace layout (`emit_order`) as the fallback.

## Pipeline

| step | file | what |
|---|---|---|
| loops | `loops.rs` | natural loops from back edges (target dominates source), innermost loop per block |
| branch odds | `flow.rs` | exit edge of the innermost loop 0.1; signed `x < 0` / `x >= 0` against a constant: the negative side 0.1; otherwise 0.5; `switch` uniform |
| block frequency | `flow.rs` | expected visit counts of the whole graph, Gauss-Seidel over reverse postorder (loops get their trip count from the exit odds) |
| chains | `chains.rs` | Pettis-Hansen: edges by weight (frequency x odds, quarter-octave buckets), tail meets head; ties: forward before back edge, fewer predecessors, `then` before `else`, source order |
| order | `chains.rs` | entry chain first (the prologue falls into it), then chains by their hottest block, so cold arms (`x < 0`, wrap arms) end up behind the hot path |

Falls back to the old layout for fewer than 3 or more than 4096 blocks, `FIRN_NO_BLOCKORDER=1` or
`FIRN_NO_LAYOUT=1`. A profile (`--profile-use`) still takes `pgo::layout` first. Only the x86-64 emitter asks.

## Why back edges go last

A loop `[step, test]` with equal weights on both cycle edges must cut the back edge, otherwise the chain
starts at `test`: the loop is entered by a jump into its middle and left by a taken jump, 3 extra taken
jumps per execution of a scan loop that runs 2-4 times.
