# Automatic ownership — design (roadmap block B, r1179/r1180)

Goal: the compiler infers ownership and lifetimes of heap objects by itself — no annotations, no borrow checker — and frees deterministically at the last use or reuses the memory in place. Whatever it cannot prove (cycles, unclear aliases) stays with the tracing GC (`docs/GC.md`). `--ownership=on` is the default; `off` turns every stage off, `check` poisons freed blocks, `strict` aborts when a freed block is still reachable.

Status: concat fusion in the lowering (`own/concat.rs`); every free comes from the FIR stage for strings (r1325 a), gc class objects (r1325 b) GcVec/GcMap/closure records (r1325 c) and in-place reuse (r1328) in `compiler/src/own/fir/`, check mode clean, on by default.

### FIR stage (r1325 a)
- Hook: `opt::optimize_with`; `prepare` before the optimizer (renames `__str_concat`/`3`/`4` -> `__own_str_concat2`/`3`/`4`, producers `inline_hint=false`), `run` after it: producer calls without a free are renamed back to the plain `__str_concat`/`3`/`4` call; no re-inlining and no re-optimization (r1338: re-inlining bought nothing at run time, OpenPlan derive 5609.2M Ir without vs 5610.7M with, and cost ~1 s compile). Only on/check, level != dev, native targets, not kernel; `FIRN_OWN_NO_FIR=1` disables it.
- Modules: `registry` (producers, consumers, borrow-all, free function), `index` (CFG, defs, use counts, bitsets), `slots` (private allocas, 8-byte cells), `prep` (per-function cache of index, slots, value users and code loads, built once and shared by summaries and root analysis), `flow` (forward may-sets per value and per cell, escapes), `summary` (per-parameter borrow, optimistic fixpoint over the call graph), `borrow` (call graph and the parallel worklist that drives the borrow fixpoint), `live` (per-site liveness, death points, must-handles), `insert` (`__gc_free_block` / `__gc_poison_block`).
- Safety rules: a site is freed only if it never reaches a sink, is not live before its own producer call, and the death point has a must-handle (value or cell that holds exactly that site). Everything else leaks to the GC.
- Cost guards: summaries only for the callee closure of functions with producer calls; functions over 40000 instructions or with sites x instructions > 200000 are skipped; per-site liveness skips blocks that do not touch the site. OpenPlan release-safe: pass 4.5 s (was 81 s), 2863 sites, 1184 frees; firnc1 0 sites.
- Measured (OpenPlan derive 300, release-safe, on, strings + gc classes): 5597M Ir vs 5556M with `FIRN_OWN_NO_FIR=1` = +0.73 % (without the revert +1.1 %), 2866 sites, 1235 frees, 598 functions reverted and re-optimized. Rest: reverted bodies skip promote/unroll. A direct `__own_str_concat2` (no `__own_str_join`) changed nothing (5596.94M vs 5596.90M). Compile time OpenPlan release-safe (wall, load ~25): off 28.8 s, on 34.2 s (pass 5.6 s, summaries 3.2 s). Pass cost (r1338): summaries run in callee-first height waves (`summary::Borrow::heights`, parallel per wave via `parfn::map_slice`, 7702 -> 3494 evaluations), the flow fixpoint only revisits dirty blocks (value users + changed block exits), roots are analyzed in parallel and applied serially; output unchanged (OpenPlan binary md5 equal, asm on 237/0 and off 207/0 equal to main). Pass 8.0 s -> 1.4 s (load ~30); the FIR stage as a whole still costs ~5 s wall on OpenPlan (pass 1.9 s + re-optimization of 598 reverted functions + pipeline effects), on/off 1.06-1.23 x wall over 3 concurrent pairs; firnc1 self-build unchanged. r1338 (main b055c6f8c): re-inline + re-optimization of the 598 reverted functions removed (stage was 0.9-1.8 s); OpenPlan release-safe wall, 5 serial off/on pairs at load 14-26: median 25.2 vs 27.4 s = 1.09 x (pair median 1.088), on runs bimodal (25-27 s or 30-33 s, same md5), FIR stage 1.0-1.3 s = the remaining cost (summary flow 0.9 s CPU, Index/Slots rebuilds 0.3 s CPU, 81 waves). r1338b: Index/Slots/value users built once per function (`prep::Cache`), height waves replaced by a dependency-driven parallel worklist (a function starts once no lower-height callee is queued or running; callers are re-queued when a summary changes, so the optimistic fixpoint is the same), roots and fresh candidates scheduled largest first (`parfn::map_weighted`). Summaries 772 -> 299 ms, roots 1145 -> 354 ms, FIR stage 1965 -> 755 ms (OpenPlan, load 12-15, same 3498 borrow evals, 2866 sites, 1235 frees, binary md5 equal to main); OpenPlan release-safe wall, 5 serial off/on pairs at load 11-16: median 27.06 vs 25.66 s (on within noise of off).
- Extension point for (c) Vec/Map/closures: add a `Shape` + producer entry in `registry`, teach `sites::find`/`flow::transfer` the shape.

### FIR stage, gc classes (r1325 b)
- `sites.rs`: value sites = `__gc_alloc_raw` call results, calls of returns_fresh functions, and the inline fast path `ptradd(load(gc_state + ST_FREE + class*8), 16)`. Defs joined by a phi are one site (union-find); a fast def without a slow partner in its phi is ignored.
- `null` constants carry no site (a phi of an object and `gc_null` keeps a must-handle; freeing null is a no-op in the runtime).
- Death points whose only handle is a derived pointer (`ptradd` into the object) free the base value.
- `summary.rs`: returns_fresh = every `ret` value carries only own value sites that reach no other sink (least fixpoint over the call graph, borrow summaries are extended to new callers on the fly). A call of such a function is a value site in the caller. A function whose returned sites are all slots owners (`gcvec_new*`/`gcmap_new` results or calls of such functions) is fresh with `Drop::SlotsOwner`, so its call site in the caller frees the slot buffer too (r1339, case `fir_child_vecret`: 0 -> 4000 frees); mixed owner/plain returns keep `Drop::Block` (header only, buffer left to the GC).
- `registry::ESCAPES` (`__gc_weak_raw`, `__gc_as_raw`, `gc_finalizer_*`, `gc_root_*`) always sink: objects with a weak ref, a finalizer or a root registration are never freed. Stores of the object into any non-private memory sink it; its children are never freed here.
- Drop calls in the source of the runtime (`__own_drop_tree*`) are in `CONSUMES`, so an object they free is never freed twice.

### FIR stage, deaths on edges (r1332)
- `edge.rs`: an object alive at the end of a block but dead on one outgoing edge (`continue`, `break`, one side of an `if`) is freed on that edge. A successor with one predecessor and no phi takes the free at its start; any other edge is split by `insert::apply_on_edges`, after the reuse step, because `reuse_apply.rs` works with the block numbers of the analysis.
- The label run (loop-carried frees) skips edges that age labels: the state at the end of the block does not describe what the loop head sees.

### FIR stage, parents with children (r1332)
- `links.rs`: `gc A { b: child }` with a parent that never leaves the function. A child is linked when it is one allocation, its only heap store is a field of the parent at a constant offset, that store cannot run twice for the same child, and nothing but null or linked children is written to the field. The flow is built again with the links: a load of the field yields the child, so a child that is stored elsewhere, returned or passed on drops its link, and the build repeats.
- A parent with links and its children form one family. It is freed after the last use of any member, by a generated function (`glue.rs`, `__own_drop_with_<offset><kind>..`) that loads the children from the fields first. If one path has no handle to a living parent at that point, the parent is freed alone as before. Children that die before the parent exists (its allocation failed) stay with the collector.
- A call that gets the parent needs a deep borrow, since it can reach the children. Parents that survive a loop round stay with `carried.rs`. A linked parent is no reuse source or target: a reused block keeps its old fields, and the glue would read them. `FIRN_OWN_NO_LINKS=1` turns links off.
- The random functions of `tools/ownership/link_gen.py` (part of `tree_fuzz.py`) read children late, share, swap, replace and keep them.

### The former AST stage (removed 23.12.2026)
- A first stage placed tree drops on the syntax tree. The arms of a `match` are not in that tree (the AST has a call `__match#N`, the arms sit in a side table), so it freed objects the arms still used: wrong results in the default mode. It also freed on one path only and took the object away from the FIR stage. FIR alone frees the same objects (OpenPlan byte-identical, binary_trees +0.02 % instructions), so the stage is gone. Test: `tests/7170_own_match_arms.fi`.
- `--opt-level=dev` runs no optimizer and therefore frees nothing early.

### State sharing in the analysis (23.12.2026)
- The state of the private cells (`flow::Cells`) is shared between all blocks and instructions that see the same one and is copied on a write. Before, every block kept two copies and `live.rs` one per instruction. OpenPlan release-safe: pass 9.7 s -> 2.7 s, compiler peak RSS on/off 1059/775 MB -> 765/771 MB, output byte-identical.

### FIR stage, tree drop (r1339)
- `own/fir/tree.rs`: a tree constructor is a fresh function whose pointer stores into the returned node only take results of tree constructors (one store per child, no other sink, no load or call on node or children). A deep-borrow parameter is only read through, transitively (flow `Mode::Deep`). A caller site built by a tree constructor whose uses are only copies, compares, private slots and deep-borrow call arguments gets `Drop::Tree` (`__own_drop_tree[_check]`). `FIRN_OWN_NO_TREE=1` turns it off, `FIRN_OWN_TRACE` prints candidates, reject reasons and `<fn> tree drops <n>`.
- Deep borrow tracks every 8-byte load through a parameter, not only `Ptr` loads: a child copied out as `u64` (`*r = *(t as *mut u64)`, case `fir_tree_rawcopy`, segfault before) escapes. The return check keeps `Ptr`-only bits for functions that return no pointer, so `sum(t) -> u64` stays a deep borrow.
- Hardening cases `fir_tree_{shared,after,structcopy,rawcopy,cycle,calls,swap,threads}` (off/on/check/strict) and the random program fuzzer `tools/ownership/tree_fuzz.py` (trees, aliases, holders, GcVec, raw copies, cycles; output off vs strict / strict without AST / on without AST).

### FIR stage, containers and closures (r1325 c)
- `registry::Drop` picks the free function per site: `Block` (`__gc_free_block` / `__gc_poison_block`) or `SlotsOwner` (`__own_drop_slots_owner[_check]` in `lib/gc/own.fi`: frees or poisons the slot buffer at word 0, checked by the slots type id, then the header). Slot buffers carry `F_SLOTS`, so they use `__own_free_masked` / `__own_poison_masked` with `OWN_MASK_SLOTS`.
- Producers `gcvec_new`, `gcvec_new_raw`, `gcmap_new` (`Shape::SlotsOwner`) return `AllocError!Gc[..]` through an sret union: the site is a pair site on the result cells (value at +8, tag at +0). Owner sites never use cell handles (a stale cell after an error result must not be freed), only loaded values.
- Loads of word 0 of an owner site (the buffer pointer, also through `ptradd x, 0`) carry the site as a derived value: buffer uses keep the container alive, a buffer that reaches a sink sinks the container, and `base_of` walks such a load back to the header for the free.
- Elements stay with the GC: storing an object into a container is a heap store and sinks the element.
- Closures: the record is a plain gc allocation (value site). `calli (load x)(..., x)` borrows `x` (the record is only read by its own body), so records called in place and passed to borrowing callers (`apply(f, x)`) are freed; stored or returned records sink. `FnRef` carries no seed (static record, free is a no-op), so a `catch` fallback phi keeps the must-handle.
- Known gap: a closure stored in a gc class field is not traced by the collector (segfault after `gc_collect`, also with ownership off) -- roadmap.
- Measured on main + (c) (release-fast binary_trees, release-safe OpenPlan derive 300, callgrind, 1 run): binary_trees 1.754G -> 1.235G Ir (0.704), GC runs 32 -> 3, RSS 21.0 -> 8.2 MB, alloc 278.8 -> 9.5 MB; OpenPlan 6.071G -> 5.601G Ir (0.922), GC pause total 134.9 -> 76.5 ms, alloc 246.6 -> 112.7 MB, 2866 sites, 1235 frees (same free count as without (c)). Compile OpenPlan release-safe user time (load ~55): off 147 s, on 172 s.

## 1. Prior art

| System | Core idea | Language requirements | Evidence (from the sources) | Take for Firn | Risk | Effort |
|---|---|---|---|---|---|---|
| Koka / Perceus | Precise RC inserted by the compiler (dup/drop at the last use), drop specialization, reuse analysis (a dead cell of the same size is reused by the next constructor), borrow inference for parameters, "functional but in-place" (FBIP) via a runtime is-unique test | Immutable data, no cycles in the RC heap, explicit control flow, whole-program knowledge of constructors | rbtree within 10 % of C++; Java needs ~10x the memory (1.7 GiB vs 170 MiB); without the RC optimizations rbtree is >2x slower; reuse can raise peak memory (no-opt version uses 11 % less on cfold); atomic RC costs 5 % (rbtree) to 59 % (nqueens) [1][2] | Reuse analysis (same size class, dead input -> output in place) and the "last use" placement; drop specialization for known-unique trees | RC everywhere is a different runtime; Firn data is mutable and may be cyclic, so Perceus' garbage-free proof does not carry over | high (as a whole), medium for reuse alone |
| Lean 4 "Counting Immutable Beans" | reset/reuse of unshared values, inferred borrowed parameters | pure functional core | "competitive with state-of-the-art compilers and often outperform them" (no numbers in abstract) [3] | borrowed-parameter inference = Firn already has it implicitly (GC does not count); reset/reuse idea same as Perceus | low | low (idea only) |
| Lobster | Compile-time RC: each allocation gets one owner (first variable/field it is stored into), all other uses borrow; RC ops only where a second owner appears; functions specialized per ownership of the arguments | Analysis interleaved with type checking in call-graph order; "cannot modify x while y borrows it" errors exist (rare: 2 places in dozens of programs) | "around 95 % of runtime reference count operations" removed; cycles not collected, only reported at exit [4][5] | The single-owner model ("first store owns, everything else borrows") and per-call-site specialization of summaries | Lobster still rejects some programs; Firn must never reject (escape.rs rule "where it cannot be decided, ALLOW") | medium |
| Nim ARC / ORC | Destructors + move semantics; `lastReadOf(x)` from a control-flow analysis turns copies into moves (sink inference), `lent`/cursor inference avoids RC for traversals; ORC adds a trial-deletion cycle collector only for types that can be cyclic (`acyclic` pragma helps) | Value semantics for containers, hooks `=destroy/=sink/=copy/=trace` per type | Web server bench: ORC max latency 6.24 ms vs mark&sweep 204.79 ms, 137 MiB vs 153 MiB; with memForSpeed M&S has higher throughput (39,562 vs 34,949 req/s) [6][7] | Last-read analysis on FIR (exactly what a "free at last use" needs), the split "acyclic types -> deterministic, possibly cyclic -> collector" | Moves need a fall-back copy when the last read is not provable — Firn would fall back to the GC instead | medium |
| Swift ARC + OSSA | Every reference is RC'd; optimizer removes retain/release pairs (RC identity, loop hoisting, code motion); OSSA puts ownership on SSA edges so the verifier and passes see owned/guaranteed values | Classes with RC header everywhere, is_unique for copy-on-write | Forum reports: retain/release in a loop disappear with `-enable-ossa-modules`; RC-identity analysis is flow insensitive; Perceus authors found Swift's RC "less effective" than Koka's [8][9][2] | Ownership kinds on FIR values (owned / borrowed / unknown) as a verifier-checked annotation of the IR, not of the source | Swift needed years; RC-everywhere is not wanted | high |
| Mojo ASAP | A value dies at its last use (not at scope end), also temporaries inside expressions; composes with "copy+del -> move" | Value types with known lifecycle methods, ownership conventions on arguments | Documented policy, no numbers [10] | Free intermediates of expression chains (str `a + b + c`) at their last use; ASAP placement instead of scope end | Low on its own; Mojo has explicit ownership conventions Firn does not | low |

Short verdict: Perceus = best reuse story, but needs an RC world; Lobster = best fit for "one owner, rest borrows" without annotations; Nim = the right analysis (last read) and the right split (acyclic deterministic / cyclic collected); Swift = proof that RC everywhere is costly to optimize; Mojo = cheapest win (ASAP for temporaries).

## 2. What Firn has today

- `compiler/src/escape.rs` + twin `lib/firnc1/escape.fi` (round 79): taint analysis on the AST for raw pointers into LOCALS (sources: locals and parameters; sinks: return, stores through foreign pointers, thread start). Interprocedural summaries per parameter, fixed point over the program. Purpose: reject `return &x`. It does not follow pointers through loads, says nothing about heap objects and does not remove any allocation.
- `compiler/src/moves.rs` (OWN-1/OWN-2): explicit move checker for structs with `fn drop(inout self)`; drop calls at scope exits in reverse order. Conservative (no conditional moves, no moves out of loops). This is scope-based RAII for opt-in types, not inference.
- `compiler/src/refparam.rs`: second-class references `&T`/`inout T` for parameters only.
- GC (`lib/gc/gc.fi`, `compiler/src/gc.rs`, `gc_lower.rs`, `nogc.rs`): non-moving, incremental mark-sweep, precise heap / conservative stack, 14 size classes with free lists, block header with type id (type id 0 = free block, ignored by `__gc_mark`), finalizers, weak refs, Dijkstra insertion barrier. `str` concatenation allocates GC blocks (`__str_concat` -> `__gc_alloc_raw` + `__gc_blit`).
- Manual memory: `rt.heap_alloc/heap_free` (page granular, block cache), `Vec` buffers (registered as GC roots), arenas (`lib/db/arena.fi`, `lib/mem/core_alloc.fi`), `RefCount[T]` (`lib/std/rc.fi`), `lib/rc/arc.fi`.
- Liveness exists only inside the register allocator (`regalloc.rs`), per function on machine values, after all FIR passes.
- firnc1 has no optimizer pipeline (no inline/opt in `lib/firnc1`): FIR passes added to firnc0's `opt` pipeline do not touch `fir_compare` / fixpoint as long as they are off by default.

Missing for ownership inference:

1. Heap escape/alias analysis on FIR: which allocation sites (`__gc_alloc_raw` calls, `__str_concat`) flow where — into a heap field, a global, a root-registered Vec, a weak ref, another thread, an unknown callee.
2. Last-use / liveness of SSA values and of their copies on FIR (including copies through stack slots and phi nodes).
3. Interprocedural summaries for heap pointers: per parameter "borrowed (not stored, not returned)", "stored", "returned"; per function "returns a fresh object" (allocation site summary).
4. Uniqueness: "at this point there is exactly one reference" — for reuse and for freeing a whole structure (tree) at once.
5. Runtime entry points: `__gc_free_block(p)` (put a block back to its size-class free list with the collector's invariants) and region allocation.

## 3. Baseline (r1180)

Measured 30.10.2026 on main `e314dc53f`, firnc0 release build of that commit, host load 19-25 (shared machine). GC share = instructions in collector + allocator functions (`__gc_*`, `gc_*`) over all instructions (callgrind; the inline fast path in callers is not counted). Pauses and counters read from the GC state block at `exit` via gdb (no code change; script below). Pause clocks are wall clock, so under load they are upper bounds.

| Load | Build | GC share (alloc + collector) | max pause | sum of pauses | GC allocations / bytes | cycles | time (user) | max RSS |
|---|---|---|---|---|---|---|---|---|
| binary_trees (`bench/firn_vs_c/firn`) | release-fast | 66.7 % (1.9 + 64.8) | 0.61-0.80 ms | 252-260 ms | 8,711,918 / ~279 MB | 32 | 0.36 s (1.79 G instr.) | 22.9 MB |
| OpenPlan `op derive` 300 pages (56,400 functions, generated by `tools/bench/format_bench.fi` with PAGES=300) | dev-fast (default) | 13.9 % (9.1 + 4.8) | 4.28 ms | 94 ms | 2,766,111 / ~247 MB | 5 | 1.39 s (7.39 G instr.) | 218 MB |
| firnc1 self-build `bin/firnc1.fi --no-cache` | firnc1 release-fast | 0 % (no GC allocation at all) | - | - | 0 GC; heap runtime (`heap_alloc`, `buf_grow`) 1.3 % | 0 | 3.70 s user / 1.13 s wall (threads; 1.36 G instr.) | 107 MB |
| Certus bbc (bin r1977, firnc-gc fork) | release | 14.2 % of busy main-thread samples (209/1475) | not measured | - | - | - | 17.7 s user | PSS 1108 MB |
| Certus heise | release | 10.5 % (120/1140) | not measured | - | - | - | 14.8 s user | PSS 1013 MB |

Certus numbers come from `tools/tempo/phases.py` (main-thread wall samples); its "gc" phase includes the GcVec/GcMap container functions, so it is an upper bound for the collector itself.

What the numbers say:

- binary_trees is collector bound (sweep 23.6 %, trace 15 %, block lookup 10.8 %, mark 9.2 %). Every tree is built, checked and dropped as a whole. A region per `check(build(d))` call or a recursive drop of a provably unique tree removes almost all of it.
- OpenPlan is allocator bound: `__gc_blit` + `__gc_alloc_fast` + `__str_concat` are string building (JSON dump, ids). Temporaries of concat chains die immediately — ASAP free / chain fusion targets.
- firnc1 does not use the GC on its hot path, so ownership brings nothing there; it stays a regression guard (compile time must not grow by more than 3 %).
- Certus is the real target but mixes DOM (cyclic, must stay GC) with many short-lived GcVec/strings.

Reproduce: `/root/jarvis/data/staff_scratch/b1own/{meas.sh,meas2.sh,gcstate.sh,cgsym.py,cert.sh}` (scratch; `gcstate.sh` finds the state block via the first rip-relative `lea` in `gc_init` and dumps it at `exit`; offsets as in `lib/gc/gc.fi`: 32 runs, 72 pause max, 80 pause total, 104 allocation count, 296 total bytes + 88 since).

## 4. Recommended approach: hybrid, escape + last use, GC as the fall-back

No RC. Ownership is a compile-time fact or nothing; where it is nothing, the object is an ordinary GC object, exactly as today. The runtime only gains a way to give a block back early.

### 4.1 Ownership states on FIR values

Every value that holds a GC pointer gets one of:

- `fresh(site)` — produced by an allocation site in this function and not yet stored anywhere.
- `owned` — the only reference is this SSA value (or one stack slot that is only read through this function).
- `borrowed` — passed to a callee whose summary says the parameter does not escape.
- `unknown` — anything else (loaded from the heap, stored into a heap field/global/Vec root, passed to an unknown callee, turned into a weak ref, sent to a thread, converted to an integer, address taken). Unknown is absorbing.

Like `escape.rs`: decidable cases are decided, everything else is `unknown` = GC. A missed optimization is acceptable; a wrong `owned` is not.

### 4.2 Analyses (all on FIR in firnc0, after `gc_lower`, before inlining finishes the big functions)

1. **Allocation-site escape** (extends the round-79 model from locals to heap sites): forward data flow over SSA + stack slots; sinks = store into memory that is not a private stack slot, return (-> summary "returns fresh"), call argument (-> callee summary), integer cast, `weak()`, thread primitives, inline asm.
2. **Interprocedural summaries** per function, fixed point over the call graph (same driver shape as `escape.rs`): per GC parameter `{borrows, stores, returns}`; per function `returns_fresh`. Recursion converges because the lattice is finite. Indirect calls and `extern` = `stores` for every argument.
3. **Last use**: backward liveness per function over FIR blocks for `owned` values. The free goes after the last use on every path; on paths where the value is dead at a branch, the free goes to the edge into the successor that no longer uses it.
4. **Uniqueness of structures (phase C)**: a tree whose every child pointer was stored only from `fresh` values of the same function family and never loaded out to an `unknown` place is unique; a drop of the root may then free recursively (drop specialization).

### FIR stage, in-place reuse (r1328, C)
- `reuse.rs` plans, `reuse_apply.rs` rewrites; only `--ownership=on` (check mode keeps poison + normal allocation), `FIRN_OWN_NO_REUSE=1` turns it off. `FIRN_OWN_STATS=1` prints `N reuses` (a reused free is not counted in `frees`).
- Candidates: a `Drop::Block` value site whose defs all have the same compile-time size class (fast path head offset or `__gc_alloc_raw` with a constant size), and an allocation of that class reachable from the free point through at most 8 blocks without a call that may allocate or reach a GC safepoint (no allocation slow path, no GC, no thread start in between). Each allocation takes at most one free; paths never cross another rewritten head.
- Blocks with several predecessors on the path get a phi (handle on the path edge, null elsewhere), so a free at the end of a loop body reaches the allocation of the next iteration. Paths that leave the chain leak the block to the GC (safe, one object per exit).
- Inline fast path: the head block is split before the free-list load; `h != 0` and no flag bits besides the mark (`F_FIN`, `F_WART`, `F_GETAN`, `F_SLOTS`, poison) -> a clone of the take block with `b = h - 16`, no unhook, `S_SINCE` unchanged (free + alloc net zero). The guards before (INIT, MULTI == 0, PHASE == 0, SINCE < LIMIT) still decide; the slow block frees `h` first when all its predecessors see `h`.
- Allocation calls: `__gc_alloc_raw(tid, size)` -> `__own_reuse_alloc(h, tid, size)` in `lib/gc/own.fi` (same checks at run time, else `__gc_free_block` + normal allocation; counter `gc_own_reused()`).
- Strings are not reused through this path (no compile-time class); self appends use growth buffers instead (r1357, below).
- Quiet callees (`quiet.rs`): a call does not block a reuse path when the callee cannot allocate or reach a GC safepoint. Greatest fixpoint over the call graph: a function is loud if it contains `CallIndirect`, `Syscall`, `ThreadSpawn` or a call to an undefined (extern) or loud function; everything else is quiet (recursion allowed). Inline allocation fast paths in a callee only pop the free list, which never holds the deferred handle, so they stay quiet. `FIRN_OWN_NO_QUIET=1` restores the old "no call at all" rule; `FIRN_OWN_STATS=1` prints the number of quiet functions.
- No plan whose handle is null on a loop back edge (a phi at a block that has a retreating predecessor besides the path edge): such a plan reuses once before the loop and costs a test per iteration (`fir_reuse_pairs` was +2.4 % Ir for one reuse, now byte-identical to `FIRN_OWN_NO_REUSE=1`).
- Measured 02.11.: `fir_reuse_quiet_call` 51.1 -> 40.1 M Ir with quiet callees. OpenPlan derive and binary_trees still have 0 reuses and stay byte-identical: 2863 of 2867 OpenPlan site definitions are string concats (no compile-time class), binary_trees frees whole trees right before `build(d)`, which allocates. Next levers: in-place string append for a dying concat input, loop-carried frees (`p = step(p)` keeps the old `p` for the GC), tree-to-constructor reuse (FBIP).

### FIR stage, in-place string append (r1357)
- `append.rs` rewrites self appends `s = s + x` (also `s + a + b`, `s + a + b + c` after chain fusion): a `__str_concat*` / `__own_str_concat*` call whose first part is loaded from the same 16-byte place the result is written to becomes `__own_str_append(s, x, y, z, drop)` (`lib/gc/own.fi`). Runs for every function in on/check/strict, also where the slot is not analyzable (sret copy at return). `FIRN_OWN_NO_APPEND=1` turns it off, `FIRN_OWN_STATS=1` prints `N append sites, M with fused drop`, counter `gc_own_appended()`.
- Growth buffers: the fallback allocates a block of the own raw class `OwnStrBuf` (tag cached at state offset 2400) with `n + n/2 + 8` bytes and keeps the used length in the last 8 bytes of the block. In place only if the block is such a buffer, not poisoned, `s.p` is the block start, the stored used length equals `s.n` (compare-and-swap when threads run) and the new length still fits before the trailer. This is alias safe without any analysis: every other copy of the buffer ends at or before the used length and never sees the new bytes; a second append from an older copy finds a larger used length and copies.
- Drop of the old block: a free that `insert.rs` placed directly after the call on the old pointer is fused into the call (`drop` 1 = free on copy, 2 = check mode: always copy, then poison). In loops the site is defined by its own previous value; `live.rs` no longer gives up on such a self append site when the old value is `must` this site and nothing else that may hold the site is live after the call (the destination cell is the new value): it frees the old pointer there, which the append fuses.
- Check mode keeps normal allocation plus poison wherever the drop was fused; unfused sites append in place in every mode (safe by the used-length rule).
- Short results (`n < OWN_APPEND_MIN` = 128 bytes) take a plain exact-size copy and never create a buffer: in OpenPlan derive 75000 of 169000 appends start from an empty string and are not appended again, so buffers there cost more than they save. Sites that were an unrenamed `__str_concat` carry flag bit 4: with an empty first part and one non-empty part the call returns that part unchanged, like `__str_concat` itself (no allocation).
- Measured 02.11. (r1360): OpenPlan derive 300 Ir 5621.3 M vs 5608.6 M with `FIRN_OWN_NO_APPEND` (+0.23 %), md5 identical; strbench 173 M (NO_APPEND 3471 M, off 6810 M). The earlier +1.1 % was the buffer-allocation path for short strings (not GC budget).

### Loop-carried frees (r1358)
- `p = q` and `p = step(p)` in loops: the old `p` is freed in the loop (`carried.rs`, `live::carried_deaths`, case `fir_loop_carried`). `FIRN_OWN_NO_CARRIED=1` turns it off.
- Liveness per seed cannot tell the old object from the new one of the same allocation. Each allocation therefore has two labels (cur, old), tracked in `gen` next to `may`. A back edge turns cur into old, but only for definitions inside that loop: a definition outside would get disjoint labels for one instance, and a free would be unsound.
- Labels that occur together in one value or cell form a class (union-find), so two class runs never free the same instance. A free whose class spans sites with different size classes is `mixed` and takes no part in reuse.

### Copy-on-write / shared immutable values (study 03.11., no code)
- Result: Firn has no implicit deep copy to elide. `str` is an immutable `{p, n}` view (let, argument and return copy 16 bytes and share the content), `Vec[T]` is a plain `{data, len, cap}` struct (a copy shares the buffer), `GcVec`/`GcMap` are gc objects passed by reference. There is no value-semantics copy that COW could defer; a refcount/uniqueness check would only add cost.
- Real copies are explicit library or runtime calls. OpenPlan derive 300 (callgrind, release-safe, ownership off, 6.08G Ir): `__str_concat` 2.90M calls / 1.13G Ir inclusive (18.6 %, of it `__gc_alloc_raw` 2.77M calls / 0.73G), `rt.mem_copy` 2.80M calls / 0.30G (json `parse_string_raw` 1.34M, `buf_push_bytes_slow` 0.53M, `keep_raw` 0.51M, `bmap_raw_set` 0.42M), `vec_grow` 0.19M calls / 26M.
- All 2.90M concat results are immutable by language, so "never written" is true for every one; the waste is the temporary: 2.8M of the calls sit in `dump.*` and `engine.*` text builders where the result is consumed once by `q(..)` (escape into a new string) and a buffer push. json (`tests/2361`: 48642 of 49174 copies in `parse_string_raw`) and csv copy once into a blob/buffer by design (offsets, no pointers into the input).
- Recommendation: no COW. Levers in order: (1) sink fusion: `push(b, q(x + y + z))` and similar one-use temp chains write the parts straight into the buffer (no alloc, no second copy), design in roadmap; (2) extend the r1357 in-place append to more chains; (3) optional zero-copy string views in std.json when the input outlives the document; (4) panic message table (11685 messages = 1.19 MB rodata in OpenPlan, 145 distinct prefixes, 188 files) as (kind, file, line, col) records.
- String literal pool: already complete, see `statics::intern_text` (firnc0) and `sema_text_static` (firnc1): one `.rodata` entry per distinct octet sequence across functions and modules on x86-64, aarch64 and wasm. Guard: `tools/strpool/check.sh`. Suffix merge would save 4 bytes in firnc1 and 8.3 KB of 704 KB (1.2 %) in OpenPlan, identical `static` arrays 1 group of 158 B: not worth it.

### 4.3 Transformations

- **A — ASAP free of temporaries**: `owned` value dead after its last use -> `__gc_free_block(p)`. First target: `str` temporaries of concat chains and of formatting, GcVec temporaries.
- **B — concat-chain fusion**: `a + b + c (+ ...)` with dead intermediates -> one `__str_concat_n` (one allocation, one copy). Pure rewrite, no runtime invariant involved; may land before A.
- **C — reuse**: a block freed by A whose size class equals the size class of an allocation that follows on the same path is handed over directly (no free list round trip): Perceus reuse without RC.
- **D — regions**: a call whose result is `owned` and whose callees allocate only into that result (summary `returns_fresh` + every store target fresh) runs with a thread-local region pointer; the whole region is released when the owner dies (binary_trees `check(build(d))`). Region chunks are ordinary GC chunks flagged "region", so a conservative pointer into a released region finds type id 0 and is ignored.

### 4.4 Runtime interaction

- `__gc_free_block(p)`: only when the collector is idle (`S_PHASE == 0`): set type id to 0, clear finalizer/slot bits, push to a size-class free list. Single-threaded (`S_MULTI == 0`) that is the global list `S_FREE`; while a cycle runs the block only gets type id 0 and the sweeper links it (deferred).
- Several mutator threads (`S_MULTI != 0`): the block goes to the free list of the CALLING thread (`tcb + FT_FREE + class * 8`, `FT_FREIN` counts it), no lock and no atomic on the list. Any block of the same size class is valid there (classes are per chunk, any thread may allocate from any chunk). Safe because a phase change needs a stopped world and the freeing code has no safepoint: between the `S_PHASE == 0` check and the push no cycle can start. `__gc_alloc_in` serves from that list whenever it is not empty (`__gc_local_ready`), also with `gc_set_local(0)`. The lists go back to `S_FREE` in `__thread_lists_all_back` (sweep init, world stopped) before the sweeper relinks type-id-0 blocks, so a block is never in two lists; a thread that ends returns its lists under the GC lock (`__thread_lists_back_locked`). While a cycle runs (`S_PHASE != 0`) the free is skipped entirely, also single-threaded (r1351: blocks allocated during a cycle are grey on the mark stack; clearing their type id let the sweeper link them into a free list and `__gc_cycle_end` traced the link word, case `fir_vec_cycle`); large blocks are skipped in multi-threaded mode. The collector reclaims them; `OWN_DEFERRED` counts it.
- Counters with threads: freed blocks and freed bytes are counted per thread (`tcb + 496` / `tcb + 504`); bytes are subtracted from `S_SINCE` with a CAS once 64 KiB have gathered, so the free path does not bounce shared cache lines. `gc_own_freed()` sums the thread table. Tree drops use a 256-entry stack on the thread's own stack instead of the global `OWN_STACK`. Check mode poisons as before; `gc_own_verify` runs only while no cycle is active.
- Write barrier: unchanged. A freed block is never the target of a barrier because only `owned` values (never stored to the heap) are freed.
- Conservative stack scan: stale copies of a freed pointer hit type id 0 and are ignored (already true for free blocks); if the block was reused they keep the new object alive one cycle longer — false retention, not unsafety.
- Finalizers: classes with a finalizer are never freed statically (the finalizer must run after collection semantics).
- Weak refs: any object whose value reached `weak()` is `unknown`; nothing that can have a weak ref is freed early.
- `#[no_gc]`: `__gc_free_block` is allowed in `#[no_gc]` code (it never collects).
- Accounting: freed bytes are subtracted from `S_SINCE`, so pacing sees the lower allocation rate and cycles become rarer.

### 4.5 Safety argument

Use-after-free is impossible if and only if: (1) the freed value is `owned` — no copy of it exists in the heap, a global, a root or another thread; (2) it is dead on every path after the free (liveness over all FIR copies, phis and stack slots); (3) no callee kept it (summary `borrows`). Every rule that cannot be shown falls to `unknown`. Stale register/stack copies are harmless because the runtime treats freed blocks as free and the program never reads them again (2).

Debug mode `--ownership=check`: `__gc_free_block` does not free but poisons the payload (0xDE pattern) and marks the header "poisoned"; `__gc_mark` and every GC read helper abort with the allocation site when they meet a poisoned block; a full `gc_collect()` at exit verifies no live object points at a poisoned block. All gates and the four loads run once with `check` before any `on` result counts.

Debug mode `--ownership=strict`: frees exactly like `on` (same passes, reuse included), but every freed block gets the poison word from payload word 1 to the block end (word 0 stays the free-list link), and `__gc_trace` aborts with exit 86 ("freed block reached the collector") when a block with type id 0 comes off the mark stack. It runs the real runtime free paths that `check` never executes (`own::runtime_text`, `own::patch_gc_runtime`; case `strict_trip`). `tools/ownership/check_all.sh --mode strict`.

### 4.6 Flag and compiler parity

- `--ownership=off|on|check|strict` (default `on`). Env override `FIRNC_OWNERSHIP` for measurement only.
- Implemented in firnc0 only (FIR pass in the `opt` pipeline, registered in `opt.rs` like the other passes). firnc1 accepts the flag and ignores it; `fir_compare` compares pre-optimization FIR, so parity is unaffected; fixpoint builds with the default `off`.
- When the prototype is accepted, the FIR pass moves to firnc1 as a twin like `escape.fi`, with a compare tool (`tools/ownership/compare.sh`: same free sites per function in both compilers).

## 5. Phases and stop criteria

| Phase | Content | Files | Done when | Stop if |
|---|---|---|---|---|
| B3.0 | Runtime: `__gc_free_block` + deferred list + poison mode; GC test suite + tests for free during mark/sweep, conservative stale pointer, multi-thread | `lib/gc/gc.fi`, `lib/firnc1/gctext.fi` (gen_gctext.sh), `tests/` | all GC tests green in 4 stages, `gc_meas` counters unchanged | free during a running cycle cannot be made safe -> only idle-phase free |
| B3.1 | Concat-chain fusion (`__str_concat_n`) | `compiler/src/strtype.rs` / `lower.rs`, `lib/gc/gc.fi` | OpenPlan derive Ir down, output md5 equal | gain < 2 % |
| B3.2 | FIR heap escape + summaries + last use; ASAP free of `owned` str/GcVec temporaries behind `--ownership=on` | new `compiler/src/own/{mod,escape_heap,summary,lastuse,insert}.rs` | `check` mode clean on all tests + 4 loads; OpenPlan GC share 13.9 % -> <= 8 % | any poison hit that is not a pass bug fixable in the pass; or < 3 % gain on OpenPlan and Certus |
| B3.3 | Reuse (same size class hand-over) | `own/fir/reuse.rs`, runtime hook | allocation count down further, peak RSS not up > 10 % | peak RSS up > 10 % |
| B3.4 | Regions / unique-tree drop | `own/region.rs`, runtime region chunks | binary_trees GC share 66.7 % -> <= 20 % | needs language annotations -> drop the phase |
| B4 | Measure the four loads against this baseline, gates green, merge | `tools/ownership/` | table in this file updated | - |

Expected gain (estimates, to be checked by B4): OpenPlan derive -5 to -10 % instructions (allocator share 9.1 % halved + fewer cycles); binary_trees up to 2-3x faster if B3.4 works (collector share 64.8 %); Certus 3-6 % CPU on string/GcVec-heavy pages; firnc1 0 % (guard only).

## 6. Measuring plan

- Same four loads, same scripts, A/B in the same session (`--ownership=off` vs `on`), callgrind instructions as the main number, user time as the second; Certus via `phases.py` with 3 alternating pairs (load noise).
- Per load: GC share, allocation count/bytes (state block), cycles, max pause, sum of pauses, max RSS, output checksum (binary_trees `expect_out`, OpenPlan dump md5, firnc2 = firnc1 bytes, Certus pixel score unchanged).
- Correctness: `--ownership=check` over `tests/` (all 4 stages), GC suite, `tools/gc_soak` short run, the four loads.
- Gates for the merge: Stage 2, fixpoint, self_compare shards, a64 run (pass is target independent, but free calls change codegen), `cargo test --release`.

### 6.1 Check and bench harness (tools/ownership/)

- `FIRNC_OWNERSHIP=off|on|check` sets the mode for every firnc0 call (the `--ownership=` flag wins; the mode is part of the build cache key; firnc1 ignores it).
- `check_all.sh [--mode check] [--out DIR] [--base DIR] [--jobs N<=3] [step...]` runs the steps of `steps.txt` (all 12 `test.sh` stages, fixpoint, lib/db, OpenPlan derive, the 20 firn_vs_c programs, Osum kernel build) as separate heavy calls with `FIRNC_OWNERSHIP` set; `--summary` writes `results.tsv/json` (exit 86 and poison hits, new FAIL lines against `--base`, output md5 differences).
- `bench.sh [--targets ...] [--runs N] [--cg ...]` builds off and on, interleaves the runs, and prints a table (callgrind Ir, median user time, max RSS, GC runs, pause max/sum, bytes allocated, output equality); the GC counters come from `gcdump.sh` (gdb at exit).

## Sources

1. Reinking, Xie, de Moura, Leijen: Perceus: Garbage Free Reference Counting with Reuse, PLDI 2021 / MSR-TR-2020-42 — https://www.microsoft.com/en-us/research/publication/perceus-garbage-free-reference-counting-with-reuse/
2. Perceus TR v4 (benchmarks, Fig. 9, section 4) — https://microsoft.com/en-us/research/uploads/prod/2020/11/perceus-tr-v4.pdf
3. Ullrich, de Moura: Counting Immutable Beans, IFL 2019 — https://arxiv.org/abs/1908.05647
4. Lobster memory management — https://aardappel.github.io/lobster/memory_management.html
5. Lobster home page — https://strlen.com/lobster/
6. Nim destructors and move semantics — https://nim-lang.org/docs/destructors.html
7. Introducing ORC (Nim blog, 2020-12-08) — https://nim-lang.org/blog/2020/12/08/introducing-orc.html
8. Swift ARC optimization notes — https://fuchsia.googlesource.com/third_party/swift/+/refs/tags/swift-2.2.1-RELEASE/docs/ARCOptimization.rst
9. Swift SIL Ownership (OSSA) — https://sources.debian.org/src/swiftlang/6.2.3-1/swift/docs/SIL/Ownership.md
10. Mojo manual, death of a value — https://docs.modular.com/mojo/manual/lifecycle/death

## Certus fork port (patch 0041)

- `tools/ownership/port_to_fork.sh <fork worktree>` copies `compiler/src/own/` (incl. `fir/tree.rs`, `returns_fresh` slots owner, deep-borrow 8-byte loads) and applies `fork_hooks.patch`, `fork_inline_attr.patch` (`#[inline]` / `#[no_inline]` attributes) and the parfn / use-mut helpers.
- The fork has no `gc_track` and its parser rejects `mod.fn[T](..)` calls: run `run.sh` with `OWN_FORK=1 OWN_NO_CACHE= OWN_SKIP="fir_str_param fir_str_escape fir_tree_rawcopy fir_tree_structcopy"` and the fuzzer with `OWN_NO_RAW=1 OWN_NO_CACHE=`.
- `--ownership=check` poisons freed blocks and aborts when a conservative stack word of another thread still points at one: `fir_tree_threads` therefore compares only `on` and `strict` against `off`.
