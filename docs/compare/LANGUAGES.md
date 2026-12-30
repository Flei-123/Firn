# Firn compared with Rust, Blood and Rattle

Date: 2026-12-27. Host: 64 threads, Linux x86-64, shared server under **load 60-120** (other jobs).
Harness: [`tools/compare/languages/`](../../tools/compare/languages/README.md). Every compiler ran as
`nobody` in a container without network (Debian trixie, clang 19, valgrind).

| | version | how obtained |
|---|---|---|
| Firn | origin/main `b0dc2eddb`, firnc0 (stage 0); firnc1 **not measured** | built from source |
| Rust | rustc 1.100.0-nightly (a36d05efa 2026-09-09), `-C opt-level=3`; "+ovf" adds `overflow-checks=on` | host toolchain |
| Blood | 0.0.25, MIT, official linux-x86_64 release, SHA-256 checked against `SHA256SUMS.txt` | GitHub release |
| Rattle | commit `3237c1496bb7`, Apache-2.0 | **documentation only, nothing run** |

## How to read this

- **Instruction counts are the reliable run-time figure.** Wall times moved by up to 3x between two runs
  (Rust `fileread` 53 ms and 161 ms) because of the load. Do not rank by a wall-time gap under about 2x.
- Fair pairs: Firn `release-safe` against Rust `+ovf`, Firn `release-fast` against Rust `-O`.
  Blood always checks overflow.
- The programs are small and written the plain way in each language, without tuning. Library choices
  differ (hash function, sort algorithm); that is part of what is measured.
- "Cause" says **verified** (checked in this run), **assumed** or **not analysed**.

## Verdict per row

| Row | Leader | Firn's position | Cause of Firn's deficit |
|---|---|---|---|
| hello, instructions | Firn | ~0.00 M; Blood 0.16 M, Rust 0.30 M | - |
| vecsum | Rust -O | fast 1.13x of Rust; safe 0.51x of Rust+ovf (Firn ahead) | not analysed |
| sort | Firn | 0.80x of Rust, 0.39x of Blood | - |
| hashtable | Firn (instructions) | 0.52x of Rust, 0.67x of Blood; wall time does **not** follow | verified for wall: 2.1 M against 0.27 M branch mispredictions and 6.7 M against 4.2 M L1 misses (Firn fast, Rust; callgrind) |
| textscan | Blood | fast 1.48x of Rust, 1.63x of Blood | not analysed |
| matmul | Blood | fast 2.9x of Rust, 10.5x of Blood; safe 4.6x of Rust+ovf | verified: Firn emits no packed `f64` instructions (no auto-vectorisation), Rust does |
| recursion | Firn | 0.76x of Rust, 0.44x of Blood | - |
| fileread | Rust -O | fast 1.11x, safe 1.12x | not analysed |
| jsonscan | Rust -O | fast 1.09x, safe 1.23x | not analysed |
| check, cold | Firn | 3.7-7.6x faster than Rust and Blood | - |
| check after 1 line | **Blood** (0.17-0.23 s) | Firn 0.93-1.13 s, 4.9-5.5x behind Blood; Rust 0.80-1.65 s | docs/CHECK.md: `check` has no reuse per module or function |
| dev build, cold | Firn | 2.6-4.5x faster | - |
| dev build after 1 line | open | run 1: Firn 1.8 s, others 3.0 s. Run 2: Rust 1.4 s, Blood 2.2 s, Firn 2.5 s | not analysed; load noise larger than the gap |
| release build, cold | Firn | 2.1-2.7x faster | - |
| release build after 1 line | Firn / Blood tie | Firn 2.0-2.4 s, Blood 2.3-2.4 s, Rust 5.4-9.9 s | - |
| unchanged rebuild | all under 0.1 s | Firn 0.03-0.09 s, behind by a few hundredths | not analysed |
| compiler memory | Firn | 99-147 MB, 1.5-2.7x below the next; warm `check`: Blood 52 MB, Firn 99 MB | assumed: Firn's `check` restarts the whole front end |
| hello size (stripped) | Firn | 1.1 / 2.8 KB; Blood 104 KB, Rust 329 KB; no shared library (Blood 1, Rust 2) | - |
| safety | Blood (1 of 22 silent) | safe: 4 of 22 silent; Rust+ovf 2, Rust -O 6, Firn fast 10 (+1 bare crash) | see below |

Generated project: 40 modules of 50 functions, 28.3k lines in each language; the edit changes one number in
one module. Program memory was **not measured** (the harness only saw its own 13 MB floor).

## Safety (22 defects, contracts counted separately)

`build` = rejected by the compiler, `runtime` = stopped with a message, `crash` = signal without a message,
`silent` = carried on.

| | build | runtime | crash | silent |
|---|---|---|---|---|
| Firn release-safe | 9 | 9 | 0 | 4 |
| Firn release-fast | 9 | 2 | 1 | 10 |
| Rust -O | 11 | 5 | 0 | 6 |
| Rust +ovf | 11 | 9 | 0 | 2 |
| Blood | 12 | 9 | 0 | 1 |

Silent in Firn `release-safe`, and why (matrix at the end):

- `data_race`: only warning F0558; `--race=error` rejects it (verified). Runs printed totals of 1000000
  and 2000000; only 2000000 is correct.
- `index_negative`: `v[-1]` returns the last element by design (SPEC, Python rule). Rust and Blood stop.
- `unwrap_empty`: `vec_pop` of an empty `Vec` returns zero (`lib/std/vec.fi`).
- `double_free`: a second `vec_free` is accepted and harmless (no memory damage), but it is not reported.

Where Firn leads: it stops `narrowing_cast` (all others cut the value silently); it rejects `ignored_error`
(Rust only warns) and the constant out-of-range index (Blood only traps). `use_after_free` is only caught at
run time in Firn; Rust and Blood reject it at build time.

The `dangling_reference` and `element_ref_across_push` cases use one `unsafe` read in Firn. The Firn
rejection comes from the borrow check, not from that read.

## Contracts

| | what exists | proved statically | needs hand proofs |
|---|---|---|---|
| Firn (main) | **none**: `requires` / `ensures` do not parse (measured) | nothing | - |
| Firn (branch `staff/firn-my4xkzs5`, **not measured**) | prover in firnc0; firnc1 checks at run time only | see that branch's docs/CONTRACTS.md | - |
| Rust | none built in (`assert!`) | nothing | - |
| Blood | `requires` / `ensures`, run-time checks; documented as "not a general static proof system" | measured: a literal argument violating `requires` fails the build; a computed argument and a wrong `ensures` stop only at run time | not applicable |
| Rattle (docs) | `requires` / `ensures` in AnTT, plus proof obligations for operators | routine safety obligations come from the borrow checker; the whole program must verify | the rest by tactic or hand proof; raw-pointer code by hand in separation logic |

## Rattle (documentation only)

- No releases and no tags on GitHub (API checked 2026-12-27), so no official binaries. Building takes
  4-6 hours on 12 cores with 32 GiB (README); no build was started. **No run-time, compile-time, size or
  memory figures.**
- x86-64 Linux with AVX2 only. A research preview that is not maintained; the README lists known holes and
  says not to use it for deployment.
- Per its guide, overflow, out-of-bounds index, division by zero, oversized shift and lossy cast are
  **proof obligations**, so a verified program cannot contain them; panics abort, stack overflow can still
  happen. A Rust dialect (`.rs`) keeps run-time panics. None of this was checked here.
- Its stated targets (debug builds 10x faster than Rust, under 100 ms incremental) are goals, not results.

## Gaps, ranked by benefit per effort

Effort estimates are judgement, not measurements.

| # | Gap | Benefit | Effort | Next step |
|---|---|---|---|---|
| 1 | `release-safe` lets a data race through with a warning | high | very low | make `--race=error` the default |
| 2 | `vec_pop` on empty returns zero | high | low | panic, or return `Option` |
| 3 | `release-fast` division by zero dies with a bare SIGFPE | low | very low | print the panic message |
| 4 | `v[-1]` silently reads the last element | medium-high | low, but a language decision | keep the Python rule or require an explicit form |
| 5 | `check` after one line: about 1 s against 0.2 s | high | high | per-module reuse in `check` |
| 6 | No auto-vectorisation (matmul 2.9-10x) | medium-high | high | vectorise simple `f64` / integer loops |
| 7 | Contracts not on main, prover missing in firnc1 | high for the goal "safe" | high | merge the branch, port the prover |
| 8 | `use_after_free` only at run time | medium | medium-high | treat `vec_free` as a move in the borrow check |
| 9 | `hashtable` mispredictions, `textscan` 1.5x | medium | medium (analyse first) | profile `Map` probing and byte loops |

Rows 1, 2 and 4 would bring Firn `release-safe` from 4 silent cases to 1 (`double_free`).

## After one changed line, up to 1 million lines (2026-12-30)

Harness: [`tools/compare/languages/scale/`](../../tools/compare/languages/scale/README.md). The same program
(4,501 files, 94,700 functions, about 1,045,000 lines) after one changed line in the last package; Firn
`f984cdc25`, Blood 0.0.26, server load 60-95, so the wall times are rough.

| 35,000 lines | check | dev build | release build |
|---|---|---|---|
| Firn | 0.05 s | 1.7 s | 0.54 s |
| Blood | 0.27 s | 2.1 s | 4.4 s |
| Rust | 0.45 s | 1.5 s | 1.5 s |

| 1,045,000 lines | check | dev build | release build |
|---|---|---|---|
| Firn | 4.7 s | 18 s | 10 s |
| Blood | 1.4 s | 112 s | 30 s |
| Rust | 4.7 s | 10 s | not measured |

The Firn times of the large program above are mostly waits for the disk. CPU work, counted with callgrind,
before and after the changes of 2026-12-30: check after one line on the large program 905 -> 777 million
instructions (about 0.5 s of CPU); release build after one line on the 35,000 line program 1,139 -> 1,050 million.
The goal of a build under 3 s on 1 million lines is **not reached**: optimizer, inliner and the front end that
follows an edit still walk the whole program.

## Not measured

Rattle (nothing run); firnc1; Firn contracts on the branch; program memory; AArch64 and Windows;
multi-threaded performance; wall times on an idle machine; compile times of real (not generated) projects.

## Raw tables, run 2 (run time and compile; safety from run 1)

- firn: firnc 0.1.0 (stage 0) — compiler for Firn (.fi) | load 64 -> 95 | generated project 28367 lines
- rust: rustc 1.100.0-nightly (a36d05efa 2026-09-09) | load 96 -> 91 | generated project 28285 lines
- blood: blood 0.0.25 (store vintage #e480e909) | load 92 -> 71 | generated project 28326 lines

### Instructions (millions, callgrind)
| program | Firn safe | Firn fast | Rust -O | Rust +ovf | Blood | safe / Rust+ovf | fast / Rust | lowest |
|---|---|---|---|---|---|---|---|---|
| hello | 0.00 | 0.00 | 0.30 | 0.30 | 0.16 | 0.00x | 0.00x | Firn fast |
| vecsum | 413.44 | 264.61 | 233.44 | 808.43 | 487.65 | 0.51x | 1.13x | Rust -O |
| sort | 487.81 | 448.73 | 563.13 | 563.13 | 1137.47 | 0.87x | 0.80x | Firn fast |
| hashtable | 329.31 | 297.64 | 567.19 | 575.44 | 442.25 | 0.57x | 0.52x | Firn fast |
| textscan | 684.09 | 680.76 | 458.72 | 577.15 | 416.55 | 1.19x | 1.48x | Blood |
| matmul | 1070.34 | 685.02 | 233.25 | 233.25 | 65.42 | 4.59x | 2.94x | Blood |
| recursion | 181.18 | 133.10 | 175.62 | 267.89 | 304.66 | 0.68x | 0.76x | Firn fast |
| fileread | 417.73 | 272.32 | 246.31 | 374.09 | 346.43 | 1.12x | 1.11x | Rust -O |
| jsonscan | 213.88 | 176.16 | 160.89 | 173.69 | 209.23 | 1.23x | 1.09x | Rust -O |

### Wall time (ms, median of 7)
| program | Firn safe | Firn fast | Rust -O | Rust +ovf | Blood | safe / Rust+ovf | fast / Rust | lowest |
|---|---|---|---|---|---|---|---|---|
| hello | 3.3 | 1.4 | 2.1 | 3.3 | 2.9 | 0.99x | 0.68x | Firn fast |
| vecsum | 141.6 | 84.1 | 164.8 | 163.6 | 464.7 | 0.87x | 0.51x | Firn fast |
| sort | 159.0 | 139.7 | 184.9 | 187.7 | 1178.4 | 0.85x | 0.76x | Firn fast |
| hashtable | 458.4 | 718.1 | 585.4 | 256.7 | 364.4 | 1.79x | 1.23x | Rust +ovf |
| textscan | 263.3 | 198.6 | 175.7 | 205.1 | 166.1 | 1.28x | 1.13x | Blood |
| matmul | 185.3 | 139.2 | 54.7 | 49.5 | 40.8 | 3.74x | 2.55x | Blood |
| recursion | 39.4 | 32.5 | 33.0 | 61.4 | 56.1 | 0.64x | 0.99x | Firn fast |
| fileread | 83.8 | 76.9 | 161.2 | 118.4 | 75.9 | 0.71x | 0.48x | Blood |
| jsonscan | 58.0 | 42.4 | 44.5 | 43.1 | 49.7 | 1.35x | 0.95x | Firn fast |

### Binary size (KB, unstripped)
| program | Firn safe | Firn fast | Rust -O | Rust +ovf | Blood | safe / Rust+ovf | fast / Rust | lowest |
|---|---|---|---|---|---|---|---|---|
| hello | 4.0 | 2.2 | 4416.4 | 4416.4 | 103.8 | 0.00x | 0.00x | Firn fast |
| vecsum | 113.8 | 67.4 | 4418.4 | 4418.4 | 136.6 | 0.03x | 0.02x | Firn fast |
| sort | 119.8 | 68.5 | 4424.5 | 4424.5 | 147.1 | 0.03x | 0.02x | Firn fast |
| hashtable | 119.0 | 68.0 | 4439.5 | 4440.2 | 144.0 | 0.03x | 0.02x | Firn fast |
| textscan | 114.0 | 67.6 | 4419.5 | 4418.9 | 136.6 | 0.03x | 0.02x | Firn fast |
| matmul | 113.9 | 67.5 | 4419.1 | 4419.1 | 135.1 | 0.03x | 0.02x | Firn fast |
| recursion | 112.7 | 62.7 | 4416.6 | 4417.0 | 123.9 | 0.03x | 0.01x | Firn fast |
| fileread | 113.2 | 66.9 | 4424.4 | 4425.3 | 144.9 | 0.03x | 0.02x | Firn fast |
| jsonscan | 113.9 | 67.5 | 4418.2 | 4419.4 | 135.1 | 0.03x | 0.02x | Firn fast |

### Binary size (KB, stripped)
| program | Firn safe | Firn fast | Rust -O | Rust +ovf | Blood | safe / Rust+ovf | fast / Rust | lowest |
|---|---|---|---|---|---|---|---|---|
| hello | 2.8 | 1.1 | 329.4 | 329.4 | 103.8 | 0.01x | 0.00x | Firn fast |
| vecsum | 86.7 | 44.8 | 330.8 | 330.7 | 136.6 | 0.26x | 0.14x | Firn fast |
| sort | 91.5 | 44.8 | 336.1 | 336.1 | 147.1 | 0.27x | 0.13x | Firn fast |
| hashtable | 91.0 | 44.8 | 342.8 | 343.3 | 144.0 | 0.26x | 0.13x | Firn fast |
| textscan | 86.6 | 44.8 | 332.3 | 331.6 | 136.6 | 0.26x | 0.13x | Firn fast |
| matmul | 86.7 | 44.8 | 331.6 | 331.6 | 135.1 | 0.26x | 0.14x | Firn fast |
| recursion | 86.3 | 40.8 | 329.5 | 329.7 | 123.9 | 0.26x | 0.12x | Firn fast |
| fileread | 86.6 | 44.8 | 336.2 | 336.8 | 144.9 | 0.26x | 0.13x | Firn fast |
| jsonscan | 86.8 | 44.9 | 330.9 | 331.7 | 135.1 | 0.26x | 0.14x | Firn fast |

All outputs identical.

### Compile wall time (s)
| command | state | firn | rust | blood | lowest | Firn / best other |
|---|---|---|---|---|---|---|
| check | cold | 0.77 | 5.88 | 3.06 | firn | 0.25x |
| check | warm | 1.13 | 1.65 | 0.23 | blood | 4.93x |
| check | unchanged | 0.04 | 0.06 | 0.03 | blood | 1.26x |
| dev | cold | 2.25 | 5.88 | 6.95 | firn | 0.38x |
| dev | warm | 2.47 | 1.42 | 2.23 | rust | 1.74x |
| dev | unchanged | 0.09 | 0.06 | 0.04 | blood | 2.40x |
| release | cold | 3.53 | 7.56 | 8.33 | firn | 0.47x |
| release | warm | 2.44 | 9.88 | 2.43 | blood | 1.00x |
| release | unchanged | 0.09 | 0.05 | 0.03 | blood | 2.69x |

### Compile CPU time (s)
| command | state | firn | rust | blood | lowest | Firn / best other |
|---|---|---|---|---|---|---|
| check | cold | 0.76 | 5.85 | 8.94 | firn | 0.13x |
| check | warm | 1.11 | 1.62 | 0.22 | blood | 4.96x |
| check | unchanged | 0.03 | 0.06 | 0.02 | blood | 1.44x |
| dev | cold | 3.91 | 9.00 | 22.85 | firn | 0.43x |
| dev | warm | 3.98 | 1.79 | 2.55 | rust | 2.22x |
| dev | unchanged | 0.09 | 0.05 | 0.04 | blood | 2.42x |
| release | cold | 9.84 | 36.92 | 34.03 | firn | 0.29x |
| release | warm | 3.12 | 37.82 | 2.95 | blood | 1.06x |
| release | unchanged | 0.08 | 0.05 | 0.03 | blood | 2.68x |

### Compiler peak memory (MB)
| command | state | firn | rust | blood | lowest | Firn / best other |
|---|---|---|---|---|---|---|
| check | cold | 99 | 179 | 265 | firn | 0.56x |
| check | warm | 99 | 144 | 53 | blood | 1.89x |
| dev | cold | 146 | 225 | 351 | firn | 0.65x |
| dev | warm | 147 | 223 | 251 | firn | 0.66x |
| release | cold | 122 | 233 | 366 | firn | 0.53x |
| release | warm | 132 | 232 | 342 | firn | 0.57x |

### Safety
| faulty program | Firn safe | Firn fast | Rust -O | Rust +ovf | Blood |
|---|---|---|---|---|---|
| add_overflow | runtime | silent | silent | runtime | runtime |
| aliased_mutable_borrow | build | build | build | build | build |
| broken_postcondition | not supported | not supported | n/a | n/a | runtime |
| contract_violation | not supported | not supported | n/a | n/a | runtime |
| contract_violation_literal | not supported | not supported | n/a | n/a | build |
| dangling_reference | build | build | build | build | build |
| data_race | silent (warned) | silent (warned) | build | build | build |
| divide_by_zero | runtime | crash | runtime | runtime | runtime |
| double_free | silent | silent | build | build | build |
| element_ref_across_push | build | build | build | build | build |
| ignored_error | build | build | silent (warned) | silent (warned) | build |
| index_constant | build | build | build | build | runtime |
| index_negative | silent | silent | runtime | runtime | runtime |
| index_runtime | runtime | silent | runtime | runtime | runtime |
| missing_match_case | build | build | build | build | build |
| mul_overflow | runtime | silent | silent | runtime | runtime |
| mutate_while_iterating | build | build | build | build | build |
| narrowing_cast | runtime | silent | silent | silent | silent |
| shift_overflow | runtime | silent | silent | runtime | runtime |
| stack_overflow | runtime | runtime | runtime | runtime | runtime |
| sub_underflow | runtime | silent | silent | runtime | runtime |
| uninitialized_read | build | build | build | build | build |
| unwrap_empty | silent | silent | runtime | runtime | build |
| use_after_free | runtime | runtime | build | build | build |
| use_after_move | build | build | build | build | build |


## Raw tables, run 1 (for the spread)

- firn: firnc 0.1.0 (stage 0) — compiler for Firn (.fi) | load 70 -> 121 | generated project 28367 lines
- rust: rustc 1.100.0-nightly (a36d05efa 2026-09-09) | load 123 -> 88 | generated project 28285 lines
- blood: blood 0.0.25 (store vintage #e480e909) | load 86 -> 72 | generated project 28326 lines

### Wall time (ms, median of 7)
| program | Firn safe | Firn fast | Rust -O | Rust +ovf | Blood | safe / Rust+ovf | fast / Rust | lowest |
|---|---|---|---|---|---|---|---|---|
| hello | 2.4 | 2.1 | 4.6 | 3.4 | 1.9 | 0.69x | 0.45x | Blood |
| vecsum | 148.7 | 113.7 | 110.5 | 217.6 | 183.1 | 0.68x | 1.03x | Rust -O |
| sort | 158.3 | 153.6 | 160.0 | 189.2 | 812.9 | 0.84x | 0.96x | Firn fast |
| hashtable | 365.6 | 528.7 | 186.6 | 188.7 | 481.1 | 1.94x | 2.83x | Rust -O |
| textscan | 229.5 | 207.3 | 177.6 | 187.5 | 161.4 | 1.22x | 1.17x | Blood |
| matmul | 159.0 | 125.3 | 72.2 | 50.0 | 266.3 | 3.18x | 1.74x | Rust +ovf |
| recursion | 44.0 | 30.3 | 39.0 | 63.6 | 49.9 | 0.69x | 0.78x | Firn fast |
| fileread | 97.6 | 117.3 | 53.1 | 68.5 | 110.3 | 1.42x | 2.21x | Rust -O |
| jsonscan | 68.4 | 52.8 | 40.3 | 31.3 | 48.0 | 2.19x | 1.31x | Rust +ovf |

### Compile wall time (s)
| command | state | firn | rust | blood | lowest | Firn / best other |
|---|---|---|---|---|---|---|
| check | cold | 0.89 | 3.65 | 3.31 | firn | 0.27x |
| check | warm | 0.93 | 0.80 | 0.17 | blood | 5.57x |
| check | unchanged | 0.03 | 0.04 | 0.03 | blood | 1.29x |
| dev | cold | 1.81 | 8.09 | 5.80 | firn | 0.31x |
| dev | warm | 1.79 | 3.00 | 3.00 | firn | 0.60x |
| dev | unchanged | 0.07 | 0.05 | 0.04 | blood | 1.80x |
| release | cold | 2.44 | 5.55 | 6.70 | firn | 0.44x |
| release | warm | 1.97 | 5.35 | 2.32 | firn | 0.85x |
| release | unchanged | 0.06 | 0.04 | 0.03 | blood | 1.75x |

