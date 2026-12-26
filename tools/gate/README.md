# tools/gate

The checks a change has to pass, and the report over the whole suite.

- `quick.sh`: the merge gate of a worker, run through heavy: `/root/jarvis/bin/heavy bash tools/gate/quick.sh` (or name single checks: `quick.sh fmt hygiene`).
  Unchanged checks and test programs are skipped (`../testskip/README.md`); `quick.sh --all` runs everything.
- `pre_push.sh`: the cheap checks (fmt and test headers of changed files, hygiene, no_german) before a push to main; install once per clone with `install_hooks.sh`, bypass with `git push --no-verify`.
- `checks.list`: the registry of checks, one line each; `checks/` holds those that need their own script; `run_check.sh` runs one, `verdict.sh` judges the run.
- `known_red.txt`: failures that exist on main. The list may only shrink: a new line, or a listed check that passes again, fails the gate.
- `full_report.sh`: every `test.sh` stage of one commit, started by the nightly after publishing.

Not in the quick gate, still needed for special work: optimiser/backend changes need the bench A/B, library changes the tests of that library.
