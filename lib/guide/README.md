# lib/guide

The language reference of `firn guide` and of the MCP tool `guide`; shipped with
the toolchain because it is part of `lib/`, so it always fits the compiler.

- `language.md`: the reference for AI assistants (`docs/FIRN-FOR-LLMS.md` links to
  it). Its examples are compiled by `bash tools/llmdoc/check.sh`.
- `sections.fi`: splits it into numbered sections.
- `guide.fi`: `answer(lib, topic)`; called by `diagnostics/aitools.fi` (command)
  and `diagnostics/mcp_tools.fi` (MCP).

Gate: `bash tools/diagcodes/run.sh` (`driver_test.py`).
