# Test bundles

Purpose: build many test programs as one, so that the library is compiled once per bundle
instead of once per test. Building was 98 % of the time of the test programs.

- `run.sh`: files on stdin, prints those that are not proven green. Caller: `../run_many.sh`.
- `plan.py`: which programs share a bundle (few added library lines, no clashing names).
- `imports.py`: imports and declared names of a source file.
- `alone.tsv`: patterns of programs that never join a bundle, with the reason.
- `affected.py`: the programs a change can break. Caller: `tools/gate/fast.sh`.
- `gate.sh`: proof, in `tools/gate/checks.list` as `bundle`.

A bundle is `root.fi` plus one copy of each test as module `case_<n>`. The program is started once
per test, in a process of its own, and reads the case number from `argv[0]`.

A bundle only ever says "green". Everything else (does not build, wrong result, hangs) is run
again alone by `../run_one.sh`, and only that run can make a test red. What a bundle could hide is
a test that is green in company and red alone; `test.sh` (every night) and `quick.sh --all` run
each program on its own.

The clashes that `imports.py` avoids are limits of the compiler: some names hold program-wide
although they stand in different modules. When one of them is fixed, its rule goes away.
