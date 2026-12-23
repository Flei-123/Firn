# Test programs

Purpose: the single definition of how one positive or negative test program is judged.

- `cases.sh`: `run_case <file> <mode>` and `run_neg_case <file>`; sourced by `test.sh` (sections 3 and 4).
- `run_one.sh <file>`: one program in its own process, for the parallel run in `tools/gate/quick.sh`.

Line 1 of a program holds the expectation (`// expect_exit:`, `// expect_out:`, `// expect_error: L:C TEXT`).
