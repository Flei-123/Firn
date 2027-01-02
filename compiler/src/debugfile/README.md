# debugfile: `--debug-file`

Puts DWARF, symbols and, on x86-64 Linux, the call stack table of a panic into `<program>.debug`.

- Entry: `debugfile::build` (`mod.rs`), called by the link step in `../main.rs`.
- `image.rs` reads the table out of a linked ELF; `stack_table.rs` moves it from the program text into the debug
  file; `loader_x86.s` reads it back when a panic walks the stack.
- The build ID (GNU note) is the digest of the linked program; program and debug file carry the same one.
- Tests: `cargo test debugfile`, gate `tools/smallprog/run.sh`.
