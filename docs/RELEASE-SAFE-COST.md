# What release-safe costs, and where the instructions go

State: 28.11.2026, `firnc` at origin/main `283bc860c` plus the two rounds of this document.
Measured with `valgrind --tool=callgrind --dump-instr=yes` on the quicksort benchmark
(`qs2.fi`, 1 000 000 `i64`, natural form `(*a)[i]`, 4 937 412 swaps),
self cost of the sort function only (both recursion entries added).

## Short answer

`release-fast` emits no checks. `release-safe` keeps three kinds of checks that fire in a
quicksort inner loop on EVERY element access or step:

1. **Bounds check** on every `Vec`/`str`/array index: `idx < len` (one unsigned compare).
2. **Negative-index test**: a negative index means "from the end" (`idx + len`), so a signed
   index needs a sign test before the bounds check.
3. **Overflow check** on every `+ - *` (`jo` after the operation).

The checks themselves are cheap (`cmp` + `jae`, `add` + `jo`). The old emitter spelled them in
a way that tripled their cost: operand copies around the compare, a result copy after it, a
TAKEN branch over the inline panic arm, the sign test as a separate compare, and an overflow
check on counters that a bounds check had already bounded.

| state | release-safe | vs release-fast | vs gcc -O2 (235.17 M) |
|---|---:|---:|---:|
| origin/main `283bc860c` | 466.86 M | 2.126x | 1.985x |
| round 1: direct bounds checks, counter kept in a register | 378.94 M | 1.725x | 1.611x |
| round 2: unsigned pre-test of the wrapped index | 331.59 M | 1.510x | 1.410x |
| round 2: + range facts from checked indices (no `jo` on bounded counters) | **304.08 M** | **1.384x** | **1.293x** |
| release-fast (same compiler) | 219.64 M | 1.000x | 0.934x |

## Where the 247.5 M extra instructions of the original came from

| part | executed | instructions | share of the extra |
|---|---:|---:|---:|
| release-fast total (reference) | | 219.40 M | |
| release-safe total | | 466.86 M | |
| bounds checks: `cmp rax,rcx` + `jb` | 33.77 M checks | 67.55 M | 27 % |
| bounds checks: operand copies `mov rax,idx` / `mov rcx,len` | 33.77 M | 67.55 M | 27 % |
| bounds checks: result copy `mov d,rax` after the check | 33.77 M | 33.77 M | 14 % |
| overflow checks: `jo` after `add`/`sub` | 33.31 M | 33.31 M | 13 % |
| rest: copies around the checked ops, lost `add [mem],1` fusion of `*swaps += 1`, `lea` turned into `add`+`mov` | | 45.3 M | 18 % |
| **sum of the extra** | | **247.46 M** | 100 % |

The bounds check alone cost **5 instructions** (`mov`, `mov`, `cmp`, `jb`, `mov`) instead of the
necessary 2, and the `jb` was a TAKEN branch over the inline panic arm on every check.

## Executed instruction mix of the sort function

| instruction | round 1 | round 2 | release-fast |
|---|---:|---:|---:|
| `jo` (overflow checks) | 33.31 M | 5.80 M | 0 |
| `jae` (bounds checks, `cmp` before each) | 33.77 M | 33.77 M | 0 |
| `jl` | 24.53 M | 8.74 M | 14.78 M |
| `js` (sign test after `sub`) | 0 | 0 | 9.75 M |
| `mov` | 102.85 M | 87.06 M | 53.29 M |
| `cmp` | 91.31 M | 75.53 M | 47.79 M |
| total | 378.94 M | 304.08 M | 219.64 M |

What is left over release-fast is the bounds check itself (`cmp` + `jae` = 67.5 M, 22 % of the
safe count), the `jo` of the `*swaps += 1` counter (4.9 M, nothing bounds it) and 33 M of `mov`
(the check returns its argument; the allocator keeps a copy because the unchecked value is
still live for the loop exit).

Per iteration of the hot loops (instructions):

| loop | release-fast | release-safe original | round 1 | round 2 |
|---|---:|---:|---:|---:|
| i loop (`while a[i] < p { i += 1 }`) | 3 | 9 | 7 | 6 |
| j loop (`while a[j] > p { j -= 1 }`) | 5 | 13 | 11 | 7 |
| swap block | 10 | 22 | 15 | 13 |

## What changed

### Round 1: direct check emission, exclusive `inout` cells in registers

`Op::CheckedIdx` / `Op::CheckedIdxV` are emitted in the DIRECT form, the same way round 90 did
it for `+ - *` (`checked_direct`):

```
cmp  idx, len          ; operands where the allocator put them
jae  .LchksiteN        ; not taken; the panic arm is at the end of the function
mov  d, idx            ; only if d got another register than idx
```

The panic arm (`mov rcx,len` / `mov rdx,idx` / `lea rdi,msg` / `jmp trampoline`) sits in the cold
half behind the function (`Emitter::cold`); message and printed values are unchanged.
Switch: `FIRN_NO_CHECKED_IDX_DIRECT=1`.

`promote.rs`: a cell behind an `inout` parameter (`*swaps += 1`) stays in a register, loaded in
front of the loop and written back on the exits (an `inout` reference is exclusive for the whole
call). x86-64 only. Switch: `FIRN_NO_PROMOTE_EXCLUSIVE=1`. Removes 20.4 M instructions from
release-safe; release-fast asm of all benchmark programs is identical.

### Round 2a: unsigned pre-test of the wrapped index (`wrapbr.rs`)

A signed index `j` needs `j >= 0` (plain) or `j + len` (from the end) before the bounds check.
The old shape in a loop was `cmp j,0; jl cold` and then `cmp wrapped,len; jae panic`. Now the
hot path is ONE unsigned compare:

```
head:  out = cmp.ge.u64 j, len ; brcond out, cold, cont      ; cmp j,len ; jae cold
cold:  wrapped = j + (len & (j >> 63)) ; checked_idxv wrapped, len ; br cont
cont:  idx = phi [head: j, cold: checked wrapped] ; ...
```

`j` in `[0, len)` takes the hot path with the original value; everything else (negative from the
end, `j >= len`, `j < -len`) runs the ORIGINAL chain in the cold block, including the original
`checked_idxv`, so the panic message and the printed index/length are identical.
Sites are only rewritten when the wrap chain is followed directly by the check against the same
length and nothing else reads the unchecked sum. x86-64 only (`wrapbr` runs there only).
Switch: `FIRN_NO_WRAPBR_CHECKED=1`. Saves 47.4 M instructions in the sort (`cmp j,0; jl` and the
copies around it, 14.9 M executions).

### Round 2b: range facts from checked indices (`rangecheck.rs`)

After `checked_idxv x, len` has passed, `x` is in `[0, 2^62]` in every block the check block
dominates, and at the end of the check block itself when `x` is read as a phi operand. For the
wrapped index the base value `s` of `s + (len & (s >> 63))` is in `[-2^62, 2^62]` (`-len <= s < len`).
The bound is the size of an object: no `Vec`/`str` has more than `2^62` elements. With these
facts the range analysis proves `i + 1` and `j - 1` of the loops cannot overflow, because the
loop phi only carries values that were bounds-checked on the edge they arrive on. The `jo`
after such a counter disappears (27.5 M executions in this program).
Switch: `FIRN_NO_CHECKED_INDEX_FACTS=1`. The pass is target independent, so aarch64 and WASM
`release-safe` code loses the same overflow checks.

Tests: 6894/6895 (round 1), 6896 (signed index loops hit the plain, the wrap and the
boundary values; result must be exact), 6897/6898 (panic below `-len` and at `len`, exit 101),
6899 (a counter whose index check does NOT dominate keeps its overflow check, exit 101).

## What the optimizer already removes, and what it cannot

- `bce` / `rangecheck.rs` removes every check whose range it can prove from loop bounds or from
  an earlier identical check (same index, same length is one check, see `Key::CIdxV`). Nothing is
  provable in this quicksort: the loop exits are decided by the DATA (`a[i] < pivot`), not by
  `i < len`, so the two compares per access stay. That is the price of memory safety here.
- Overflow of the `*swaps += 1` counter is not bounded by anything, the `jo` stays.
- The copy `mov d,idx` after a check is the next small thing: the check returns its argument,
  so the address could use `idx` itself. A narrow register-allocator merge measured 363 M before
  round 2; a wider variant made the i loop longer and was dropped.

## The wall time gap of release-fast (1.13 - 1.17x gcc with 0.93x the instructions)

Measured by the previous round with the sort function extracted from the asm and linked into a C
harness (same memory, same data, same timer; `as --64` + `gcc -no-pie`):

| experiment | wall time vs gcc |
|---|---:|
| Firn asm as emitted | 1.12 - 1.13 |
| all sign tests (`js`, `cmp j,0; jl`) deleted from the hot version | 1.13 (no change) |
| redundant second `cmp i,j; jg` after `cmp i,j; jle` deleted | 1.14 (no change) |
| 8 alignments of the function start | 1.12 - 1.15 (alignment noise +-1.5 %) |
| `*swaps += 1` kept in a register (promote of the `inout` cell), 4 alignments each | 1.128 -> 1.112 (-1.4 %, not significant under load) |

The per-iteration sign test (hypothesis of r1695) is NOT the cause. About 85 % of the run time is
branch mispredicts (9.7 M of them, equal in both). What differs is the latency between a
mispredicted exit and the next mispredicted branch: gcc keeps `a[i]` and `a[j]` in registers
(speculatively loaded BEFORE the i loop, reused by the swap), so after the i loop the first j
test is a register compare. Firn loads `a[j]` after the i loop, 4-5 cycles later on the critical
path of every second mispredict, and reloads both elements for the swap. Next step: hoist the
first load of the j loop above the i loop (the i loop has no stores) and forward the loaded
values into the swap.

### Wall time of release-safe after round 2

Median of 9, runs alternating over all binaries in one session. Run A at load 10-12 (nearly quiet),
run B at load 37-41 (noise about +-5 %). The two release-fast rows are the same machine code.

| binary | ms (load 10-12) | x vs C | ms (load 37-41) | x vs C |
|---|---:|---:|---:|---:|
| C gcc -O2 | 109.8 | 1.00 | 139.0 | 1.00 |
| Firn release-fast | 127.2 / 126.3 | 1.16 / 1.15 | 148.5 / 154.0 | 1.07 / 1.11 |
| Firn release-safe round 1 | 128.3 | 1.17 | 165.3 | 1.19 |
| Firn release-safe round 2a | 123.9 | 1.13 | 144.9 | 1.04 |
| Firn release-safe round 2a+2b | 123.4 | 1.12 | 152.9 | 1.10 |

On this benchmark release-safe is now as fast as release-fast: about 85 % of the time is
mispredict recovery, which the extra checks (well predicted, never taken) do not lengthen. The gap
to C (1.12 - 1.16x) is the same for both and is the load latency after a mispredicted exit
described above, not the number of instructions.

### Confirming the cause in C (compiler barrier)

`qs.c` with gcc -O2 and an empty `asm volatile("" ::: "memory")` between the i loop and the j loop
(V1: the first `a[j]` load can no longer be issued before the i loop) and a second one after the j
loop (V2: the swap must reload `a[i]` and `a[j]`, as Firn does). Median of 11, alternating, load 13.8:

| binary | ms | x vs C |
|---|---:|---:|
| C gcc -O2 as is | 110.2 | 1.000 |
| C, barrier V1 (late first `a[j]` load) | 122.5 | 1.111 |
| C, barrier V1 + V2 (late load, reload in the swap) | 123.4 | 1.120 |
| Firn release-fast | 129.2 | 1.172 |
| Firn release-safe | 125.4 | 1.137 |

The placement of the two loads alone costs gcc's own code 11-12 %, about two thirds of the gap of
release-fast and most of the gap of release-safe. Round r1696 below tested the load hoist and the
forwarding in Firn's own code: that part of the conclusion does not hold there (the sign test stays refuted).

## Round r1696: load hoisting, load forwarding and block layout do not close the gap

Question: is the wall time gap of `qs2.fi` (release-fast, 0.93x the instructions of gcc, 1.12-1.16x the
wall time) caused by the placement of the loads of `a[i]` / `a[j]`?

Answer, measured: only a few percent. Everything below was measured with `tools/walltime/wall.py`
(pinned to the quietest core whose SMT sibling is idle, `nice -20`, runs alternating in one session,
per-round ratio against the C binary of the same round, 31-40 rounds) and each variant at four
function alignments (`tools/walltime/align.sh`: function start shifted by 0/16/32/48 bytes).
The same binary moves by up to 3 % with alignment alone, so only the mean over the four alignments is
quoted and nothing below 3 % is a finding.

What was built (branch `staff/firn-mx0y2cxr`, commit `c4d65197e`, NOT in main): pass `loadhoist`
(`FIRN_NO_LOADHOIST=1`, `FIRN_NO_LOADHOIST_CHECKED=1`), runs once after `signver`. A join block `x` whose
immediate dominator `h` reaches it only through a store-free loop (the loop must advance, so spin waits are
excluded) gets its leading loads, their address chains and their index checks moved to the end of `h`
(placed after the last store or check of `h`, so a compare with a memory operand stays fused). In the sort the
first `a[j]` load now sits in the loop head before the i loop, and the first j test is a register compare.
Panic order: the hoisted index check can fire before a check inside the loop (only visible when both fail).

| variant (release-fast, mean of 4 alignments, x vs gcc -O2) | ratio |
|---|---:|
| origin/main | 1.111 - 1.126 (four sessions) |
| + `loadhoist` (first `a[j]` load before the i loop) | 1.111 - 1.112 |
| + hand-edited asm: `a[i]`, `a[j]` kept in registers into the swap (gcc structure) | 1.117 |
| + hoist + hot blocks laid out as one fall-through chain (hand-edited) | 1.087 - 1.093 |
| + hoist + forwarding + layout | 1.079 |
| release-safe origin/main / + `loadhoist` | 1.141 / 1.122 |

Instructions (callgrind, sort function): `loadhoist` fast 219.64 M -> 224.81 M, safe 304.08 M -> 309.25 M
(+1 per swap round: the `a[j]` load is no longer fused into the compare). That breaks the "safe <= 304 M" rule
for a gain that is inside the alignment noise, so the pass was not merged.

Other causes ruled out:

| experiment | result |
|---|---|
| early return before the prologue (emulated shrink wrapping) | no change (guardsplit already evaluates the guard at the call sites) |
| depth limit of the recursion, Firn / C at depth 4, 8, 12, 16, 64 | 1.064, 1.047, 1.056, 1.062, 1.079: the gap is already there in the big partitions, so it is not call or small-partition overhead |
| gcc with a barrier between the loops (V1) / after the j loop (V2), same session | 1.091 / 1.106, origin/main Firn 1.099: the barrier variants have Firn's structure, they say gcc's whole code is faster, not that the load placement is the cause |

The scan loops have an expected run length of about 2 on random data, so every level of the recursion
pays about two mispredicts per swap round. The remaining 8 % are not explained by load placement. The one
lead with a measured effect is the block order of the hot path: laying `bb5, bb6, bb42, bb8, bb9, bb10, bb43,
bb11, bb12, bb13, bb14, bb15` out as a fall-through chain removes two jumps and the duplicate `cmp i,j` per swap round
and was on average 2-3 % faster than the same code in the original order (hoist + layout against hoist only: better at three of four alignments; layout without the hoist was not measured). That is a layout pass, not a load pass (roadmap r1698).

Tools: `tools/walltime/wall.py` (alternating wall time), `align.sh` (alignment sweep of one function in an asm
file), `ir.sh` (callgrind instructions of the hottest function).

## 23.12.2026: which checks fall, and why (r1697)

Three sources of proofs, each its own small module:

| module | proves | example |
|---|---|---|
| `loopver.rs` + `region.rs` | overflow of addresses inside a loop, by comparing the base and the bound with `2^48` once in front of a copy of the loop | `p + i * 8` for a `p` from `mmap` |
| `constbound.rs`, checked-index facts in `rangecheck.rs` | what a branch against a constant or a passed index check says about the counter behind it | `a[i]` then `i + 1` |
| `bitrange.rs` | results of `& \| ^ >>` | `x - ((x >> 1) & m)`, the distance `(k & 63) \| 1` |
| `monotone.rs` | the entry values bound a counter that only rises or only falls | `x - 500` for a counter from 0 |

If a test in front of a versioned loop fails, the original loop runs with every check and every panic in
its place. A cast to 64 bits is no proof of sign (tests 7140 to 7142): earlier versions took it for one
and dropped index checks that could fire.

`loopver` and the value rewrites `truncmask`, `addrcopy`, `bitsel`, `bswapload`, `divrem` also run in `dev-fast`.
They move no statement across a line, so line numbers and values at a breakpoint stay what they were.
Instruction counts of one compiler against the next: `bench/firn_vs_c/run.sh`.

## 24.12.2026: cheaper checks (r1803, r1793)

A check that stays can still cost less. On x86-64 the load in front of a checked `+ -` or signed `*`
becomes its memory operand (`regalloc/checked_load_op.rs`); on AArch64 checked `+ - *` compute on the
registers of their operands (`a64checked.rs`). In both, the originals for the panic message are only
fetched in the panic arm.

## 24.12.2026: checked loops vectorise

A loop with checked `+ -` on lanes or a checked sum becomes a vector loop (`vectorize/guard.rs`). The vector
loop never panics. It proves that no iteration it covers would have panicked and leaves the rest to the
scalar loop, which keeps every check, so the panic happens at the same place with the same message.

- Lanes (`dst[i] + src[i]`): the overflow bits of a chunk are collected and tested in front of its stores. A
  set bit leaves the vector loop before anything of the chunk is written. Such a loop needs its accesses
  disjoint; `add_into(&a, &a)` stays scalar.
- Sums (`s = s + x`): a vector adds in another order, so a per-lane test cannot tell whether a prefix of the
  scalar sum overflows. Instead every added value has to be below `2^(width-2) / 2^bits(count)`, and the
  start value small enough. Larger values fall back to the scalar loop.
- Without stores the bits are tested once behind the loop; a hit runs the whole loop again as scalar code.

A checked product of two loaded factors is now `mov; imul mem` (`regalloc/checked_load_op.rs`).

| instructions, x86-64, safe vs `rustc -O` | before | after |
|---|---:|---:|
| `vecforeign` | 4.40x | 2.28x |
| `vecsum` | 2.76x | 1.77x |
| `vecsub` | 2.58x | 1.92x |
| `matmul` | 1.61x | 1.37x |

## 24.12.2026: counters of counted loops, tests in front of a loop

- `tripbound.rs`: a counter that only grows by constants in a counted loop stays below its start plus trips
  times step, also through inner counted loops (`k = k + 1` next to `j < n` needs no overflow check).
- `loopver.rs` also tests stack addresses and the values array indices enter a loop with (`hi` of a
  reversal against the array length). The copy without the check runs only if the test passed; otherwise the
  original loop panics exactly where it did.

| instructions, release-safe, before this work -> after | x86-64 vs `rustc -O` | AArch64, absolute |
|---|---:|---:|
| `jsonscan` | 2.41x -> 1.83x | 737.5 M -> 591.0 M |
| `fannkuch` | 1.56x -> 1.39x | 1680.3 M -> 1166.8 M |
| `qsort` | 1.18x -> 1.14x | 697.5 M -> 668.1 M |
| `vecforeign` | 4.40x -> 2.28x | 102.3 M -> 36.2 M |
| `vecsum` | 2.76x -> 1.77x | 76.1 M -> 34.9 M |
| `vecsub` | 2.58x -> 1.92x | 43.1 M -> 33.1 M |

What still costs in release-safe: the x86-64 vector loops are 128 bits wide (no AVX2, r1604), overflow and
index checks whose operands are data (`matmul`, `qsort`, `spectral_norm`), and recursion that release-fast
turns into a loop (`fib`). `jsonscan` now runs at the speed of release-fast; what is left is code generation
(a byte copy loop that `rustc` turns into a memory copy).

## 27.12.2026: two gaps that had nothing to do with checks

- `memcpy_idiom/`: a copy loop may carry further counters (`at = at + 1` next to `j`). Copies of 16 to 256
  bytes between disjoint ranges move 16 byte blocks, tested at run time.
- `switchform.rs` (late pass, native targets): six or more `x == K` branches in a row become a switch. A
  switch over at most 256 values now always gets a jump table.

| instructions, safe vs `rustc -O`, 37 pairs | before | after |
|---|---:|---:|
| `jsonscan` | 1.83x | 1.00x |
| geometric mean | 1.064x | 1.046x |
| worst (`vecforeign`) | 2.27x | 2.27x |

Comparison base: `rustc -O` uses SSE2 only on x86-64. What keeps the vector loops behind it: the checked
lane addition costs an overflow test per block (`rustc -O` wraps), and `vecsub` `smear` reloads the `Vec`
header every round because nothing proves that its stores miss the header.

## 30.12.2026: against `rustc -O` with the same vector width

`bench/rust_suite.sh` now builds both sides for SSE2 by default (`SIMD=avx2` for both wide). Before, Firn
used its AVX2 loops against Rust's SSE2 ones, which flattered the vector pairs. Instructions, release-safe,
37 pairs, `firnc` at `f984cdc25` against the changes of r1178:

| | `rustc -O` | `rustc -O -C overflow-checks=on` |
|---|---:|---:|
| average | 1.058x -> 1.017x | 1.043x -> 0.998x |
| worst | 2.07x -> 1.84x | 2.05x -> 1.82x |

| pair | `rustc -O` | checked Rust |
|---|---:|---:|
| vecforeign | 2.07 -> 1.84 | 2.05 -> 1.82 |
| vecsum | 1.66 -> 1.27 | 1.66 -> 1.27 |
| vecsub | 1.51 -> 1.39 | 1.51 -> 1.39 |
| fannkuch | 1.38 -> 1.38 | 1.31 -> 1.30 |
| matmul | 1.37 -> 1.37 | 0.35 -> 0.35 |
| bitmap | 1.29 -> 1.16 | 1.46 -> 1.30 |
| nbody | 1.27 -> 1.12 | 1.27 -> 1.12 |
| mandelbrot | 1.24 -> 1.17 | 1.24 -> 1.17 |

What changed: four SSE2 vectors per pass for 64-bit lanes; `and` + compare with zero is one `test`; a
compare that only steers branches is repeated per branch (`cmpclone.rs`); commutative operations compute
into the loop variable; several `static` arrays behind one index are addressed as `[symbol + i*8]`; the
frame pointer also goes with an odd number of pushes.

What is left above 1.2x:

- `vecforeign`, `vecsum`: the checked lane addition and the checked sum need 6 and 2 extra instructions per
  two elements; `rustc -O` wraps.
- `matmul`: two `jo` per element in a loop of five instructions.
- `vecsub`: its scalar loop is not unrolled, because the trip count is only known at run time.
- `fannkuch`: the swap loop runs 8 instructions per swap; LLVM unrolls it completely.

## 01.01.2027: loops with a run-time limit are unrolled

`compiler/src/unroll_runtime/`: a small loop `while i < n` (step one, no calls) runs four copies of
its body per branch in front of the scalar loop. Every check stays in every copy.

| release-safe vs `rustc -O`, 37 pairs | before | after |
|---|---:|---:|
| average | 1.017x | 1.011x |
| `vecsub` | 1.387x | 1.200x (1.2003) |
| `strbuild` | 1.017x | 0.979x |

No pair got worse at release-safe; `fannkuch` release-fast went from 1.197x to 1.217x (a shift loop
of at most ten passes pays the entry test, and without checks nothing shows how short it is).
`bin/firnc1.fi`: text +0.2 %, build time unchanged.

Still above 1.2x, and why:

| pair | ratio | cause |
|---|---:|---|
| `vecforeign` | 1.84 | `dst[i] + src[i]` is checked: the SSE2 overflow test costs several instructions per vector; release-fast alone is 1.205x |
| `fannkuch` | 1.38 | the swap loop runs at most five times; LLVM unrolls it completely, Firn keeps test and branch |
| `matmul` | 1.37 | two real overflow checks (`imul`, `add`) per element of an 8x unrolled loop; release-fast is 0.89x |
| `vecsum` | 1.27 | the vector loop carries the overflow test that `rustc -O` does not have; release-fast is 0.86x |

## 01.01.2027: release-safe against release-fast (r1803)

Goal: `release-safe` executes at most 5 % more instructions than `release-fast`. NOT reached.
37 pairs of `bench/rust_suite.sh` (SSE2, callgrind), safe / fast, before -> after:

| | before | after |
|---|---:|---:|
| arithmetic mean | 1.171x | 1.154x |
| geometric mean | 1.153x | 1.139x |
| `spectral_norm` | 1.224x | 1.000x |
| `vecstore` | 1.844x | 1.469x |
| `strbuild` | 1.255x | 1.225x |

No program got worse at release-safe.

- `loopver_offset.rs`: `BUF[base + j]` with a bounded `j` is tested once in front of the loop.
- `vectorize/guard.rs`: with a constant operand the lane overflow test is one `andnot`.
- `blockfacts.rs`: an index check bounds its index for the rest of its block (`buf[n] = x; n = n + 1`).

What is left, by program (safe / fast):

| program | ratio | cause |
|---|---:|---|
| `qsort` | 1.61 | data-dependent indices; the check hands back a copy that is read in other blocks (`idxreuse.rs` is block local), the checked loop is not rotated |
| `matmul`, `matmul700` | 1.54, 1.40 | two real overflow checks (`imul`, `add`) per element |
| `vecforeign`, `vecsum` | 1.53, 1.49 | overflow of loaded data, tested per lane |
| `vecstore` | 1.47 | same, for `+ 1` on loaded data |
| `binary_trees`, `fib40`, `fib` | 1.45, 1.42, 1.36 | not the checks alone: release-fast turns the second recursion into a loop with an accumulator, which release-safe cannot (a checked sum must not be re-associated: operands and place of the panic would change) |

The three recursive programs and the four with overflow checks on data already add more than the whole
5 % budget. Reaching it needs a language decision (what a panic reports, or which overflow is checked when).
