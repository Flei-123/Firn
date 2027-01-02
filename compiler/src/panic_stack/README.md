# panic_stack: the call stack of a panic

A panic prints its call stack (function, file, line, inlined functions included) in every level with checks, on hosted
x86-64 Linux, AArch64 Linux and Windows. A kernel, a `#[panic_handler]`, release-fast and `FIRN_FUNCTION_SECTIONS=1`
print the message only. No `eh_frame`: the compiler writes a table and an unwinder walks the stack with it. Nothing
runs outside the panic path.

- `mod.rs` (entry, called by `codegen_x86::emit` and `codegen_a64::emit`), `contexts.rs` (encodes the inline contexts), `sites.rs` (reads the text of one function;
  the function cache keeps the result with the text), `table.rs` (writes the table). Positions of inlined code: `../inline_sites.rs`. The inline chain reaches
  `sites.rs` as the DWARF discriminator of `.loc`, which is written only when a table is built.
- Unwinders: `lib/firnc1/panicstack_x86.s` (both compilers, also Windows), `unwind_a64.s` (firnc0).
- firnc1 writes the same format in `lib/firnc1/panicstack.fi`.
- Library panics call `rt.panic_trace()` (`lib/std/rt.fi`), an empty function the compiler redirects to
  `.Lpanic_trace`.
- `--debug-file` (`../debugfile/`) moves the table out of the program; the unwinder stays the same.
- Tests: `tests/7690_*` to `tests/7699_*`, probes `tools/langprobe/debugging.probe`, `tools/panicstack/run.sh`.

## Table format

`.Lstk_table` is a stream of records, one per call site a panic can run through, in address order. A record is:

| Field | Meaning |
|---|---|
| uleb | distance of the return address from the previous one (the first: from `.Lstk_anchor`); 0 ends the table |
| uleb tag | bit 0: a new function starts; bit 1: inlined, same context as the last inlined record; bit 2: inlined, a context reference follows; bit 3: the file changes; rest: line delta, zigzag |
| if bit 0 | uleb frame, uleb file string id, uleb name length, name octets. The line delta starts from 0 |
| if bit 3 | uleb file string id |
| if bit 2 | uleb context id, zigzag difference from the last referenced one (the first: from 0) |

frame 0: the return address is at `[fp+8]`, the caller's frame pointer at `[fp]`. frame `n` > 0 (no frame pointer):
x86-64 has the return address at `[sp + 8*(n-1)]`, the caller's `sp` is `sp + 8*n`; AArch64 has it in the link
register (only the innermost function can be frameless there).

`.Lstk_ctx` holds one entry per distinct inlined level, four ulebs: line of the call, name id, file id of the
call, distance back to the parent entry (0 = the function itself). A context id is the entry's octet offset plus 1.
String ids index `.Lpanicstr`/`.Lpanictext` (the pool of the panic messages); ids 4..7 are the fixed words of the
printer. firnc1 inlines nothing and writes no contexts.

## Output

`  at <function> (<file>:<line>)` per frame, innermost first. Of more than 32 frames the first 24 and the last 8 are
printed with `  ... N frames omitted` between; counting stops at 4,194,304 frames.
