# tools/testskip

A test whose inputs equal those of its last green run is not run again
(`skipped, unchanged since <commit>`). The mechanism is shared by all projects of the server and
lives in `/root/jarvis/tools/testskip` (its README says what counts as an input and what is never
recorded). On a machine without it every test runs.

Here:
- `skip.sh`, `hooks.sh`: point to the shared mechanism.
- `always.tsv`: tests that are never skipped, with the reason.
- `gate.sh`: proof with this compiler that after every kind of edit the affected test runs
  (`test.sh` section 1c, `quick.sh` check `testskip`).

Entry points: `test.sh` (through `hooks.sh`), `tools/gate/run_check.sh` (every check of
`checks.list`), `tools/testcases/cases.sh` (every test program), `tools/fui/run.sh`.

`test.sh --all` and `quick.sh --all` run everything and refresh the records; `TESTSKIP=off` turns
skipping off. A skipped test counts as tested only because its inputs are identical: run `--all`
before a release, after a change of the machine's toolchain, and otherwise about once a week.
