# compiler/src/effects

`needs` / `assumes`: which outside resources a function touches. User text:
docs/EFFECTS.md, decisions: docs/design/effects.md. Twin: lib/firnc1/effect*.fi,
which has to print the same words.

| file | task |
|---|---|
| `mod.rs` | entry points: `prepare` (frontend, before contracts), `check` (after lowering), `is_root` (lowering) |
| `parse.rs` | the clause between result type and body |
| `require.rs` | `--require-needs`, per parsed file (called by `modules.rs`) |
| `syscall_table.rs` | what a system call number reaches |
| `origin.rs` | where a value in raw FIR comes from (descriptors, syscall numbers) |
| `solve.rs` | least fixed point over the call graph |
| `report.rs` | messages and call chains |
| `set.rs` | the resources as bits |

Gate: `bash tools/effects/run.sh` (check `effects`).
