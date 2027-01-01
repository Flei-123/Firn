# tools/substitutes

Gate `substitutes`: the replaced clock, random bytes and files of `--test`
builds (docs/TEST-SUBSTITUTES.md). Run by `tools/gate/quick.sh`
(tools/gate/checks.list) or directly with `bash tools/substitutes/run.sh`.

| file | task |
|---|---|
| `run.sh` | the gate, both compilers |
| `substitutes.fi` | tests that must pass |
| `hidden.fi` | negative control: the real files must be invisible |
| `plain_build.fi` | a substitute outside `--test` must stop the program |
| `clauses.fi` | the hooks in std must not widen `needs` |
