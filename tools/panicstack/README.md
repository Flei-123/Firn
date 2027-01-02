# tools/panicstack

`run.sh`: the gate of the call stack of a panic (`compiler/src/panic_stack/`). It builds `tests/769*.fi` with firnc0
and firnc1, for x86-64, AArch64 (qemu) and Windows (Wine), and compares every frame with the `// trace:` lines.
`FIRNC0=`/`FIRNC1=` take other compiler binaries. Called by `test.sh`.

`size.sh`: ratchet on the size of the stack table as a share of the release-safe compiler (a few seconds of
compiling, x86-64 only; the encoding is the same on every target). Lower its limit when the table shrinks.
Called by `test.sh` after `run.sh`.
