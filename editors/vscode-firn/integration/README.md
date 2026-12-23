# integration

Test of the extension inside a real VS Code on headless Linux: completion,
signature help, symbols and an F5-style debug session with a breakpoint.
Needs `xvfb-run`, `gdb`, `python3` and an unpacked VS Code:
`VSCODE_DIR=<dir> bash integration/run.sh`. `index.js` is the test itself.
Unit tests without VS Code: `node --test test/`.
