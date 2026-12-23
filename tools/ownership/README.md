# tools/ownership: checks for the ownership pass

- `run.sh`: every program in `cases/` in the modes `off`, `on`, `check`, `strict`. Output must match `off`; the `*_count` and `*_freed` cases also require a number of frees.
- `tree_fuzz.py`: random programs, each mode against `off`. `link_gen.py` adds functions with parents and children of other classes. Example: `python3 tree_fuzz.py --firnc <firnc> --lib <lib> --count 200 --out <dir>`; failing programs land in `<dir>`.
- `port_to_fork.sh`, `fork_hooks.patch`, `fork_inline_attr.patch`: bring the pass to the compiler fork.

`test.sh` stage 21f runs both checks. The code under test: `compiler/src/own/`, `lib/gc/own.fi`.
