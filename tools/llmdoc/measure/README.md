# First-attempt measurement

Ten typical tasks (`tasks.md`) that a model writes in Firn once, without compiling. `grade.sh DIR` compiles `DIR/task1.fi` .. `task10.fi` with release-safe and compares the output. `oracle/` holds a passing solution for every task; `bash tools/llmdoc/measure/grade.sh tools/llmdoc/measure/oracle` must print `pass=10/10` (it validates the grader).

How to measure a model:

1. WITHOUT the reference: give the model `tasks.md` only, no tools, no file access; save each answer as `task<N>.fi`.
2. WITH the reference: give the model `docs/FIRN-FOR-LLMS.md` in its context, then `tasks.md`.
3. Run `grade.sh` on both directories; the success rate on the first attempt is `pass/10`. Repeat with several models and runs.
