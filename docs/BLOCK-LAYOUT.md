# Block layout (x86-64), roadmap r1698

Where the blocks of a function stand in the emitted code decides how many jumps the hot path takes.
`compiler/src/blockorder/` computes that order without a profile; `regalloc.rs` only asks it
(`blockorder::thread_empty_blocks`, `blockorder::order`) and keeps the old trace layout (`emit_order`) as the fallback.

## Pipeline

| step | file | what |
|---|---|---|
| threading | `thread.rs` | blocks that emit no code (no instructions, or only copies the allocator made free, or constants that stay immediates) are skipped: every edge points at the first block behind them; skipped blocks that nobody reaches any more are not emitted |
| loops | `loops.rs` | natural loops from back edges (target dominates source), innermost loop per block |
| branch odds | `flow.rs` | exit edge of the innermost loop 0.1; integer `==` true 0.35, `!=` true 0.65; signed `x < 0` / `x >= 0` against a constant: the negative side 0.1; otherwise 0.5; `switch` uniform |
| block frequency | `flow.rs` | expected visit counts of the whole graph, Gauss-Seidel over reverse postorder (loops get their trip count from the exit odds) |
| chains | `chains.rs` | Pettis-Hansen: edges by weight (frequency x odds, quarter-octave buckets), tail meets head; ties: forward before back edge, fewer predecessors, `then` before `else`, source order |
| order | `chains.rs` | entry chain first (the prologue falls into it), then chains by their hottest block, so cold arms (`x < 0`, wrap arms, rare `==` arms) end up behind the hot path |

Falls back to the old layout for fewer than 3 or more than 4096 blocks, `FIRN_NO_BLOCKORDER=1` or
`FIRN_NO_LAYOUT=1`. `FIRN_NO_THREAD=1` keeps the layout but not the threading. A profile (`--profile-use`) or an
instrumented build (`--profile-gen`) takes the old path entirely. Only the x86-64 emitter asks.

## Why threading comes first

`if / else if` chains leave joins behind that carry only phi copies. After allocation most of these copies are
free (same register), so the block prints nothing but a label and a `jmp` to the next join. Laid out as chains
they cost one `jmp` each (`bb27 -> bb24 -> bb21 -> bb12`: three jumps for one arm). Threading makes every arm
jump once, straight to the real join. The predicate is `emits_no_code` in `regalloc.rs`: it repeats the early
returns of `emit_inst` for `Copy` and `Const`.

## Why `==` is unlikely

`if ld8(buf, k) == 65 { c += 1 }` is false almost always. With 50/50 the rare arm became the fallthrough and the
hot path took a jump per test (`bytecount`: 8 more taken jumps per iteration). gcc and LLVM predict integer
equality as false too.

## Why back edges go last

A loop `[step, test]` with equal weights on both cycle edges must cut the back edge, otherwise the chain
starts at `test`: the loop is entered by a jump into its middle and left by a taken jump, 3 extra taken
jumps per execution of a scan loop that runs 2-4 times.

## Measured (callgrind, bench/firn, release-fast; old = main 84e465fe6)

| program | Ir old -> new | taken jumps old -> new |
|---|---|---|
| qs2 (quicksort 1M i64) | 269.53 M -> 261.75 M | 40.81 M -> 27.37 M |
| bubblesort | 216.57 M -> 207.48 M | 36.17 M -> 26.91 M |
| jsonscan | 659.00 M -> 614.50 M | 113.00 M -> 71.50 M |
| statemachine | 577.56 M -> 557.42 M | 115.13 M -> 95.00 M |
| bytecount | unchanged | unchanged |
| branchy (4 equal arms) | unchanged | 120.0 M -> 165.0 M |

`branchy` is the one place where the old trace layout was better: four equally likely arms, the old layout kept the
decision chain in line and every arm out of line.
