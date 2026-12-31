# Rebuild after an edit: where it has to go (r1848, r1867)

Goal: one changed line rebuilds the OrientOS kernel in under 1.5 s and a program of one million lines in under 3 s.

## What one line changes

The generated program of about one million lines (`tools/compare/languages/scale/`, `--scale large`), release-safe,
one constant changed in `pkg_25.fi`, compared with `--emit=fir-opt`: **2 of 95 586 function bodies differ**. A rebuild
nevertheless decodes, inspects, emits and assembles all of them.

## How others do it

| | Unit of reuse | Whole program step left over |
|---|---|---|
| Go | package object; export data carries the bodies that may be inlined elsewhere ([compiler README](https://go.dev/src/cmd/compile/README)) | link |
| Rust | two codegen units per module; a unit is rebuilt when a body in it, or one inlined into it, changes ([partitioning](https://doc.rust-lang.org/nightly/nightly-rustc/rustc_monomorphize/partitioning/index.html)) | link |
| Zig | declaration; a resident compiler with its own incremental linker, rebuilds in 30 to 300 ms ([devlog](https://ziglang.org/devlog/2026/)) | in place update |

## The two ways, and the choice

**Objects per module and a linker.** Our optimizer inlines across modules and finds facts about the whole program, so a
unit still depends on bodies elsewhere. A unit also rebuilds far more than the two functions that changed, and data,
panic tables, stack tables and labels would have to be split and linked. The output would only stay equal to
`--no-cache` if full builds were split the same way.

**A compiler process that stays.** It saves loading the kept program and the cache (about 0.25 s of 6.3 s). Without
knowing what depends on what it still runs everything, and its memory is a second place that can be stale.

**Choice: what Rust and Zig share, per function, on disk.** Firn already has the pieces per function: raw FIR
(`rebuild/`), optimizer results, emitted text and assembled fragments (`fncache/`). What is missing is the record of
who depends on whom, so that unchanged functions are not looked at. The built-in assembler stays the linker of the
per function artifacts, the output stays one object, and every build remains comparable byte for byte with
`--no-cache`. A resident process can be put on top later; the record it would need is the same.

## Stages

| | What | Proof |
|---|---|---|
| 1 | The steps that stay whole program in any design fit the budget | byte identical output, stage times |
| 2 | Optimizer only for the functions that can see the change | `tools/check/run.sh`, random edits against `--no-cache` |
| 3 | Code generator and front end stop loading unchanged bodies | the same |
| 4 | Hosted programs: ownership and pruning from stored references | the same, `tools/ownership/run.sh` |

**Stage 1** comes first because these steps alone were above the goal: after an edit of the one million line program
the merge of the kept program, pruning, ownership, code generator, assembler and linker took over 3 s.

Measured (31.12.2026, the one million line program, release-safe, one line, median of 7 runs taken in turns with
the build before, 64 cores at load 17 to 25): pruning 374 to 166 ms, `inline_once` with its batch 910 to 543 ms,
merge of the kept program 889 to 678 ms, the whole build 7.13 to 5.87 s. Output identical to the build before and to
`--no-cache`. Stage 1 is not finished: ownership, code generator, assembler and linker are unchanged.

**Stage 2**, design. A full build keeps per function: its body after each step that lets other functions read it
(first clean-up, each inlining round) and its share of the whole program facts (parameters it keeps, whether it can
unmap memory, its call sites). After an edit the pipeline runs over the changed functions, everything that embeds or
calls them as far as those bodies change, and the stored bodies of their callees. A function whose share of a fact
changed sends the build back to the full pipeline. The passes that read the whole program and therefore need the
record: `inline_local` (call graph), `inline_once` (call counts), `nocapture`, `promote::nounmap_functions`;
`closure_spec` appends functions and forces the full pipeline until it takes part.
