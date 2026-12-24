# dargs: default and named arguments

Rewrites every call with defaults or `name: value` arguments into a plain
positional one before the type checker (`docs/DEFAULT-ARGS.md`).

- `mod.rs`: entry points. `apply`/`apply_late` from `main.rs`, `apply_new` and
  `bind_method` from `lambda.rs`, `finish` once no instance can appear anymore.
- `call.rs`: which signature a call reaches. `sigs.rs`: signature table.
- `bind.rs`: arguments to parameters. `walk.rs`: tree walk.

Twin: `dargs_run` in `lib/firnc1/mono.fi`. Tests: `tests/3910_*`, `tests/3950_*`,
`tests/3951_*`, `tests/7400_*`, `tests/neg/default_args_*`.
