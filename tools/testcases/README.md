# Test programs

Purpose: the single definition of how one positive or negative test program is judged.

- `cases.sh`: `run_case <file> <mode>` and `run_neg_case <file>`; sourced by `test.sh` (sections 3 and 4).
- `run_one.sh <file>`: one program in its own process.
- `run_many.sh`: the programs named on stdin in parallel, for `tools/gate/quick.sh` and `stage1.sh`.
- `bundle/`: many programs built as one, the first try of `run_many.sh`.
- `stage1.sh`: `tests/*.fi` through firnc1 (`test.sh` section 154).

Line 1 of a program holds the expectation (`// expect_exit:`, `// expect_out:`, `// expect_error: L:C TEXT`).
