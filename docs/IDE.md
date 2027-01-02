# Firn in VS Code

Open a file, write, press F5, see errors live, get completion. Extension: `editors/vscode-firn` (`.vsix`).

## Linux (5 steps)

1. Build the compiler: `cargo build --release --manifest-path compiler/Cargo.toml` (gives `compiler/target/release/firnc`).
2. Put `tools/firn` and `compiler/target/release` on `PATH` (`firn`, `firnc`), `export FIRNLIB=<repo>/lib`.
3. Pack and install the extension: `bash editors/vscode-firn/package.sh /tmp/out && code --install-extension /tmp/out/vscode-firn-*.vsix`.
4. `firn new hello && cd hello && code .` (a console project: `fn main() { println("hi") }`).
5. Open `src/main.fi`, press **F5** (or the play button top right): it debugs the program (Linux with `gdb`), Ctrl+F5 runs it. Errors appear while typing.

## Windows (5 steps)

1. Run `irm https://playground.fleitec.com/firn/install.ps1 | iex` in PowerShell (or unzip `firn-<ver>-windows-x86_64.zip` from the channel and double-click `INSTALL.cmd`). It installs to `%LOCALAPPDATA%\firn`, sets `PATH` and runs `code --install-extension`.
2. Open a new terminal: `firn new hello`, `cd hello`, `code .`.
3. Open `src\main.fi`, press **F5**.
4. Check: `firn doctor` prints the tool locations; `firn update` fetches the newest release.

## What the extension does

| Feature | How |
|---|---|
| Errors while typing | `firnc --lsp` compiles the buffer with the real front end (imports, prelude), debounced 150 ms |
| Completion | names in scope, keywords, prelude (`println`, `Vec`, ...), members after `mod.` (e.g. `io.`) and after `value.` (Vec, str, numbers, struct fields and methods) |
| Signature help | parameters of the call under the cursor |
| Outline, symbol search | declarations of the file and of the workspace |
| Quick fixes | apply a `help:` suggestion (did-you-mean, missing import, unused result) |
| Hover, Go to Definition | locals, functions, structs, consts; `io.print_line` jumps into `lib/std/io.fi` |
| Rename | scope aware |
| Format on save | `firnfmt` through the language server |
| Run (play button, Ctrl+F5) | `firn run`: the project of the file (nearest `firn.package`), else the single file |
| Debug (F5) | Linux with `gdb` and `python3`: breakpoints, stepping, variables (adapter `tools/dap`); elsewhere F5 runs the program |
| Tasks | `Terminal > Run Task > firn`: build, test, check, run, fmt; problem matcher `$firnc` |
| Snippets | `main`, `for`, `forr`, `struct`, `impl`, `vec`, `map`, `fstr`, `pl`, `test`, ... |

## Settings

`firn.path`, `firn.compilerPath`, `firn.formatterPath`, `firn.libPath` (FIRNLIB), `firn.optLevel`, `firn.saveBeforeRun`, `firn.server.enabled`. Empty paths use `PATH`.

## Limits

- Windows: `firn run` needs no GNU tools (firnc writes the program itself). Only x86-64 Windows, console and window programs; `firn` is the same driver on Linux and Windows. `firn doc`, `firn repl`, `firn build --target` and registry/git dependencies exist only in the source-tree script `tools/firn/firn` for now.
- Go to Definition follows `import` of std and relative modules, not package dependencies.
- Debugging needs `gdb` and `python3` and works on Linux only; see docs/DEBUGGER.md.

## Tests

`bash tools/lsp/run.sh` (real LSP clients), `cd editors/vscode-firn && node --test test/`, `bash tools/firn/test_firn.sh`.
