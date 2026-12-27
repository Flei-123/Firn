# `firnc check`: all errors, without building

```
firnc check [OPTIONS] FILE...
firnc1 check [OPTIONS] FILE...
```

`check` runs the front end of a build (lexer, parser, `comptime`, monomorphization,
type, borrow, race, send, unsafe, escape and match checks, lowering) and stops.
It prints the messages of a build with the same codes, order and exit code, also
with `--diag=json`. It runs no optimizer, code generator, assembler or linker and
writes no output file.

- Options are those of a build (`--profile=`, `--unsafe=`, `--race=`, `--target=`,
  `--package DIR`, `--test`, `--timings`, `--no-cache`, ...). Options that write a
  file (`-o`, `--emit=`, `--lock`, `--header`, `--def`, `--deps-out`) are refused.
- Several files are several programs, checked one after the other. A file needs a
  `main`, as in a build.
- The language server checks buffers with it.

## Errors only a build finds

They come from the back end and are rare:

- `#[constant_time]`: a branch on a secret value (seen by the code generator);
- target limits of the code generators (system call arguments, types a backend
  does not support);
- inline `asm` the assembler rejects;
- symbols the linker cannot find, missing libraries of `#[link_lib]`.

## Unchanged programs

A check that passed is remembered in the compile cache (docs/CACHE.md), under the
key of a build: compiler binary, flags, environment, manifests, every source, and
the included files and variables read. A hit prints the warnings again and does not
parse. A failed check is never remembered. Programs with `comptime` blocks are
always checked again, like they are always built again.

## After a small edit

A passed full check also stores what it learned about each declaration. After an
edit inside function bodies only the changed functions, and whatever their new
facts touch, are checked again; the stored warnings of the rest are reported with
them. Whenever that cannot give the answer of a full check (a changed import or
type, an error that decides which warnings are reached, ...) the whole program is
checked; `FIRN_CACHE_LOG=1` names the reason.

## firnc1

Same command and refusals. Differences: it remembers nothing (every check runs the
front end), and it has the message gaps of its builds. A missing `main` is reported
by `check` only; a firnc1 build notices it at the linker.

Gate: `bash tools/check/run.sh`.
