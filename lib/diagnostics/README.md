# lib/diagnostics

The data and code behind the diagnostic codes; shipped with the toolchain
because it is part of `lib/`.

- `codes.tsv`: one line per message, `code<TAB>title<TAB>pattern`; `{}` stands for
  any text. A new message is one new line with the next free code. Embedded by
  `compiler/src/codes.rs` and `codes.fi`, which must match the same way.
- `codes.fi`: `code_head` / `code_report` of the self-hosted compiler.

`F0000` is what an unlisted message gets; `F0001` covers command line, file and
package failures without a line of their own.

Gate: `bash tools/diagcodes/run.sh`.
- `explain/F0123.md`: pages of `firn explain`; `pages.fi` finds them, `aitools.fi`
  holds the driver commands.
- `check.fi` runs the compiler with `--diag=json`; `fix.fi` is `firn fix`;
  `mcp.fi` (protocol), `mcp_tools.fi`, `mcp_tools.json` and `moddoc.fi` are
  `firn mcp`.
