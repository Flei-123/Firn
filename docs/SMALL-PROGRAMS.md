# Small programs

## `--opt-level=release-small`

The checks of `release-safe` (arithmetic, bounds, unwrap), optimized for size. Left out are the passes that buy
speed with code: inlining, loop unrolling, vectorizing and closure specialization
(`compiler/src/size_level.rs`). On Linux the program is linked without symbols and
DWARF. The call stack of a panic stays complete: it has its own table.

Loops that `release-safe` inlines, vectorizes or unrolls run slower. Use it where size matters more than tempo.

## `--debug-file`

Writes `<program>.debug` next to the program. It holds DWARF and symbols (for gdb, which finds it through the
debug link) and on x86-64 Linux also the call stack table of a panic. Works at every build level.

| at run time | a panic prints |
|---|---|
| debug file next to the program | message, file and line, and the full call stack |
| no debug file | message, file and line, and a note naming the missing file |
| debug file of another build | message, file and line, and a note that it does not match |

Both files carry the same GNU build ID (`readelf -n`). The name is the program path plus `.debug`: rename or
copy them together.

## Where it works

| | release-small | `--debug-file` |
|---|---|---|
| firnc0, x86-64 Linux | yes | yes |
| firnc0, AArch64 Linux | yes (untested) | DWARF and symbols only, the call stack table stays in the program (untested) |
| firnc0, Windows, macOS | passes left out, linking unchanged (untested) | refused |
| firnc1 | not available | not available |
