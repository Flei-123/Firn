# tools/panicstack

`run.sh`: the gate of the call stack of a panic (`compiler/src/panic_stack/`). It builds `tests/769*.fi` with firnc0
and firnc1, for x86-64, AArch64 (qemu) and Windows (Wine), and compares every frame with the `// trace:` lines.
`FIRNC0=`/`FIRNC1=` take other compiler binaries. Called by `test.sh`.
