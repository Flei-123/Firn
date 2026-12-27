# tools/testskip

A test whose inputs equal those of its last green run is not run again
(`skipped, unchanged since <commit>`). One place decides: `skip.sh`.

Entry points:
- `test.sh` (through `hooks.sh`): every call of a script under `tools/` or of `test_opt.sh`, and `cargo test`.
- `tools/gate/quick.sh` / `run_check.sh`: every check of `checks.list`.
- `tools/testcases/cases.sh`: every run of a test program.

`test.sh --all` and `quick.sh --all` run everything and refresh the records.
`TESTSKIP=off` turns the module off. Without `strace` nothing is skipped.

## What counts as an input
- Stage scripts: every file the run touched, recorded with `strace` (`parse.awk`): content of what was
  read, listing of directories that were listed, absence of what was probed (so a new file that shadows
  an import runs the test), executed tools and their libraries. The compiler binary is one of them.
- Test programs: the program is compiled again every time (cheap through the compile cache) and runs
  only if its bytes, its header lines, or a file it reads at run time differ.
- Both: machine id, kernel, command line, environment (without the per-session variables).
  Repository files are bound by content; `/usr`, `/lib`, `/bin` by size, inode and mtime.

Declaring the inputs per stage in a table was the other option. It was rejected: the stage scripts
read library modules, data and helpers that no table would list completely, and a missed input
skips a red test.

## Never recorded
Red, timed-out and aborted runs; runs that wrote a file they had read; network connections out of the
machine or to a service the run did not start; a file edited while the test ran. Test programs that
read the clock or random bytes, load
shared libraries, open sockets or start threads always run. Scripts whose result depends
on time, load, network, hardware or a foreign server are listed with the reason in `always.tsv`.

Negative tests and `firnc --test` files always run (compiling is the test).

## Records
`$TESTSKIP_DIR` (default `~/.cache/firn-test-records`), per machine, shared by all worktrees and
parallel runs: written through a temporary file and a rename, checksummed (a damaged record runs the
test), capped at `TESTSKIP_MAX_MB` (200), oldest first.

## Limits
Recording sees files, not: the wall clock in stage scripts (hence `always.tsv`), and state inside a
server that already runs. A new stage that depends on such a thing needs a line in `always.tsv`.

## Merge rule
A skipped test counts as tested only because its inputs are identical. Run `--all` before a release,
after a change of this folder or of the machine's toolchain, and otherwise about once a week.

## Proof
`bash tools/testskip/gate.sh` (test.sh section 1c, quick.sh check `testskip`).
