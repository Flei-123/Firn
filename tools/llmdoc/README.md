# tools/llmdoc

Compiles every code block of `lib/guide/language.md` (the Firn reference for AI assistants) and of the top `README.md` with the current compiler.

- `check.sh [DOC.md ...]`: entry point, both documents without arguments; `FIRNC` selects the compiler, `LLMDOC_OPT` the opt level (default `release-safe`). Run by `test.sh` section 152.
- `extract.py`: splits a Markdown file into cases.

Block kinds (the fence language, or its second word: `rust firn` is checked as `firn` and coloured as Rust on GitHub):

| Fence | Meaning |
|---|---|
| `firn` | must compile and exit with 0; a following `output` block must equal stdout |
| `firn-build` | must compile, is not run |
| `firn-error` | must fail to compile; every `// error: TEXT` line, and every line of a following `output` block except the `-->` position, is a substring of the diagnostics |
| `firn-test` | compiled with `--test`, no `not ok` line allowed; with a following `output` block it must fail and report each of its lines |

Directive comments at the top of a `firn` block: `// exit: N` (expected exit code), `// stdin: a\nb` (input, `\n` is a line break), `// build-only` (compile, do not run).

When a language change breaks an example, fix the example in the document (and the surrounding text), not the checker.
