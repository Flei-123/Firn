# Firn for VS Code

Language support for Firn (`.fi`): live errors, completion, hover, go to definition, rename, format on save,
debug with F5, run with Ctrl+F5, tasks with problem matcher, snippets.

F5 debugs on Linux (needs `gdb` and `python3`; settings `firn.gdbPath`); elsewhere F5 runs the program.
Needs `firnc` (language server) and `firn` (run) on `PATH` or set in the settings `firn.compilerPath` / `firn.path`.
Install guide: `docs/IDE.md`. Package: `bash package.sh OUT_DIR` (gives `vscode-firn-<version>.vsix`). Tests: `node --test test/`; in a real VS Code: `integration/run.sh`.
AI assistants (Copilot, Claude, ...) do not know Firn: the command `Firn: Open reference for AI assistants` opens `FIRN-FOR-LLMS.md`, the verified language reference (bundled by `package.sh`, source `docs/FIRN-FOR-LLMS.md`). Put it into the assistant's context or point its instructions file at it.
MPL-2.0.
