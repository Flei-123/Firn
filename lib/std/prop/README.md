# std/prop

Runtime of property tests (docs/PROPERTY-TESTS.md). Loaded by the compiler for a
test build that has one; user code does not import it.

| file | job |
|---|---|
| `engine.fi` | random search, child processes, replay, report |
| `capture.fi` | output of a failing child: reason line and failure signature |
| `source.fi` | the choice sequence behind one input, shared with the child |
| `values.fi` | generators: choices to values and their description |
| `shrink.fi` | makes a failing choice sequence smaller |

Callers: the harness written by `compiler/src/proptest/`.
Gate: `tools/proptest/run.sh`.
