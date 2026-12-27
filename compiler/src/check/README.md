# compiler/src/check

`firnc check FILE...` (docs/CHECK.md). It runs the front end of a build
(`main.rs::run` with `Emit::Check`) and stops after lowering, so there is no
second path that could disagree with a build.

- `cli.rs` - command line; called from `main`.
- `verdict.rs` - the remembered success of an unchanged program.

Gate: `tools/check/run.sh`.
