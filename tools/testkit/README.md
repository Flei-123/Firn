# tools/testkit -- shared test helpers (shell and Python)

Replaces the ~240 private copies of `ok()`/`bad()` and the ~58 copies of a PPM reader found by the
cross-project audit (07.10.2026). Repos use it by path: `FIRN` (default `/root/firn`).

Shell (`testkit.sh`, source it): `ok`, `bad`, `check "label" cmd...`, `check_out "label" want cmd...`,
`tk_tmpdir` (scratch dir in `$D`, removed on exit), `tk_summary [name]`. Counters `pass` and `fail`; the printed lines are
`  OK    label` / `  FAIL  label`, byte for byte the old copies (section runners grep for them).

    . "${FIRN:-/root/firn}/tools/testkit/testkit.sh"

Python (`testkit.py`):

    sys.path.insert(0, os.path.join(os.environ.get("FIRN", "/root/firn"), "tools/testkit"))
    from testkit import Kit, read_ppm, parse_ppm, parse_ppm_np, ppm_diff, ppm_crop, ppm_to_png

Many files at once (`parallel.sh`): `par_each <worker> [serial table]` runs one worker per input line with a folder
of its own, prints the results in input order and turns a dead worker into a red run; `par_tally` adds up what the
workers report. `TEST_JOBS` (8, at most 16) is the one setting for how many run at once. `serial.tsv` lists, with the
reason, what never runs beside another program. Proof: `parallel_test.sh` (test.sh section 21c).

`adopt.py FILE.sh ...` switches scripts that carry the exact old pair of definitions (counters `pass`/`fail`) to the kit
(`--dry-run` shows which); scripts with another form are reported and left alone (Certus `CHECKS`/`FAILS`, OpenPlan
`check(ok, what)` are not covered yet: 100+ files, see the roadmap).

`reject.sh`: the "both compilers reject it" rule of `tools/{parser,types,sema}_compare.sh`.

`selftest.sh` runs in Firn's `test.sh` section 21c.

The compiler: `firnc.sh` (source it) and `firnc.py` give `FIRNC`, else the compiler built in the own
checkout, and stop when there is none. No script names another checkout's compiler:
`compiler_path_gate.sh` (run by `selftest.sh` and the check `compilerpath`).
