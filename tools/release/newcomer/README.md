# tools/release/newcomer

The stranger's 5-minute path: install with the README command into an empty home, then console program, web API and fUi window.

Entry point: `../newcomer.sh [--windows] [--live]` (merge check `newcomer`; the nightly runs it with `--windows`).

- `steps.tsv`: the commands of the stranger, one list for Linux and Windows (check name, folder, command; `{exe}` is the program suffix).
- `windows.ps1`: runs the list on a Windows PC, reached through `heavy --anywhere`.
- `user_environment.ps1`: saves and restores the user environment of that PC, also when the job is killed.
- `window_check.py`: Linux check that the desktop app opens its window.
