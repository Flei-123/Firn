# What release-safe costs, and where the instructions go

State: 28.11.2026, `firnc` at origin/main `283bc860c`. Measured with
`valgrind --tool=callgrind --dump-instr=yes` on the quicksort benchmark
(`qs2.fi`, 1 000 000 `i64`, natural form `(*a)[i]`, 4 937 412 swaps),
self cost of the sort function only (both recursion entries added).

## Why release-safe has about twice the instructions

`release-fast` emits no checks. `release-safe` keeps two kinds of checks
that fire in a quicksort inner loop on EVERY element access or step:

1. **Bounds check** on every `Vec`/`str`/array index: `idx < len`
   (unsigned compare, so a negative index that stays negative after the
   Python style wrap `idx + (len & (idx >> 63))` is caught as well).
2. **Overflow check** on every `+ - *` (`jo` / `jc` after the operation).

Not present in this program: division checks (no `/` in the loops except the
pivot `/ 2`, a constant divisor, so both division checks are dead) and
narrowing-cast checks (no narrowing `as`).

The checks themselves are cheap (`cmp` + `jae`, `add` + `jo`). The cost was
in how the old emitter spelled them.

### Before: where the 247.5 M extra instructions came from

| part | executed | instructions | share of the extra |
|---|---:|---:|---:|
| release-fast total (reference) | | 219.40 M | |
| release-safe total | | 466.86 M (2.128x) | |
| bounds checks: `cmp rax,rcx` + `jb` | 33.77 M checks | 67.55 M | 27 % |
| bounds checks: operand copies `mov rax,idx` / `mov rcx,len` | 33.77 M | 67.55 M | 27 % |
| bounds checks: result copy `mov d,rax` after the check | 33.77 M | 33.77 M | 14 % |
| overflow checks: `jo` after `add`/`sub` | 33.31 M | 33.31 M | 13 % |
| rest: copies around the checked ops, lost `add [mem],1` fusion of `*swaps += 1`, `lea` turned into `add`+`mov` | | 45.3 M | 18 % |
| **sum of the extra** | | **247.46 M** | 100 % |

So the bounds check alone cost **5 instructions** (`mov`, `mov`, `cmp`,
`jb`, `mov`) instead of the necessary 2, and the `jb` was a TAKEN branch over
the inline panic arm on every check (33.8 M taken jumps, which a front end
pays for in fetch bubbles).

Per iteration of the hot loops (instructions):

| loop | release-fast | release-safe before | release-safe after |
|---|---:|---:|---:|
| i loop (`while a[i] < p { i += 1 }`) | 3 | 9 | 7 |
| j loop (`while a[j] > p { j -= 1 }`) | 5 | 13 | 11 |
| swap block | 10 | 22 | 15 |

### What the optimizer already removes, and what it cannot

- `bce` / `rangecheck.rs` removes every check whose range it can prove from
  loop bounds or from an earlier identical check (same index, same length is
  one check, see `Key::CIdxV`). Nothing is provable here: the loop exits are
  decided by the DATA (`a[i] < pivot`), not by `i < len`.
- The sign test of the wrap (`cmp j,0 / jl`) stays in the j loop for the same
  reason (`j` is decremented, so `j >= 0` is not an invariant). It was
  measured NOT to matter for wall time (see below).
- Overflow of `i += 1` / `j -= 1` is impossible once the access `a[i]`
  passed its bounds check (`i < len <= 2^62`), but the optimizer does not
  model that fact, so the `jo` stays. This is the next candidate: about
  27.5 M `jo` instructions in this program.

## What changed (this round)

`Op::CheckedIdx` / `Op::CheckedIdxV` are now emitted in the DIRECT form,
the same way round 90 did it for `+ - *` (`checked_direct`):

```
cmp  idx, len          ; operands where the allocator put them
jae  .LchksiteN        ; not taken; the panic arm is at the end of the function
mov  d, idx            ; only if d got another register than idx
```

- The panic arm (`mov rcx,len` / `mov rdx,idx` / `lea rdi,msg` / `jmp trampoline`)
  moved into the cold half behind the function (`Emitter::cold`), so there is
  no taken branch on the hot path any more.
- The message and the values the trampoline prints (`index=` / `len=`) are
  unchanged; the arm reloads both from where they live.
- Switch: `FIRN_NO_CHECKED_IDX_DIRECT=1` restores the old emission.
- Cases that keep the old path: `d` lives in a stack slot, index and length
  are both memory operands, the index is a constant, a length that does not
  fit `imm32`.

### After (direct bounds checks + the `*swaps` cell kept in a register)

| part | instructions |
|---|---:|
| release-safe before | 466.86 M (2.128x release-fast, 1.985x gcc) |
| after the direct bounds checks only | 399.31 M (-14.5 %) |
| after both changes | **378.94 M** (1.725x release-fast, 1.611x gcc), -18.8 % |
| of which bounds checks: `cmp` + `jae` (33.77 M checks) | 67.55 M |
| of which overflow checks: `jo` | 33.31 M |
| rest (index copies `mov d,idx`, the work itself) | 278.08 M |
| release-fast with the same compiler | 219.64 M (was 219.40 M, +0.11 %: the promoted counter is loaded and stored once per loop entry) |

The second change is in `promote.rs`: a cell behind an `inout` parameter
(`*swaps += 1`) used to stay in memory because the update sits in a branch
that does not dominate every loop exit. An `inout` reference is valid and
exclusive for the whole call, so loading it in front of the loop and writing
it back on the exits is always allowed. x86-64 only (the exclusivity facts
exist only there); switch `FIRN_NO_PROMOTE_EXCLUSIVE=1`. It removes 20.4 M
instructions from release-safe (the counter update was `load ptr`, `load`,
`add`, `jo`, `load ptr`, `store`) and changes nothing in any of the 39
benchmark programs in release-fast (asm identical).

Not included, measured: merging the checked index result with the index
register in the register allocator when the index dies at the check gives
363.16 M (-15.8 M more). A wider variant (also when the index stays live)
made the i loop one instruction longer (376.4 M) and was dropped. The copy
`mov d,idx` is the next thing to remove, by using `idx` itself as the address
operand (the check returns its argument unchanged).

## The wall time gap of release-fast (1.13 - 1.17x gcc with 0.93x the instructions)

Measured with the sort function extracted from the asm and linked into a C
harness (same memory, same data, same timer; `as --64` + `gcc -no-pie`):

| experiment | wall time vs gcc |
|---|---:|
| Firn asm as emitted | 1.12 - 1.13 |
| all sign tests (`js`, `cmp j,0; jl`) deleted from the hot version | 1.13 (no change) |
| redundant second `cmp i,j; jg` after `cmp i,j; jle` deleted | 1.14 (no change) |
| 8 alignments of the function start | 1.12 - 1.15 (alignment noise +-1.5 %) |
| `*swaps += 1` kept in a register (promote of the `inout` cell), 4 alignments each | 1.128 -> 1.112 (-1.4 %, not significant under load) |

Conclusion: the per-iteration sign test (hypothesis of r1695) is NOT the
cause. About 85 % of the run time is branch mispredicts (9.7 M of them, equal
in both). What differs is the latency between a mispredicted exit and the
next mispredicted branch: gcc keeps `a[i]` and `a[j]` in registers
(speculatively loaded BEFORE the i loop, reused by the swap), so after the i
loop the first j test is a register compare. Firn loads `a[j]` after the i
loop, 4-5 cycles later on the critical path of every second mispredict, and
reloads both elements for the swap. Next step: hoist the first load of the j
loop above the i loop (the i loop has no stores) and forward the loaded
values into the swap.
