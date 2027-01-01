# tools/testcache

Gate of "`--test` does not run unchanged tests again" (docs/TESTRUNNER.md).
The logic is `compiler/src/testcache.rs`; the purity check is `watched_are_pure` in
`compiler/src/effects/mod.rs`. Run: `bash tools/testcache/run.sh` (check `testcache`).
It also counts processes and file opens of `--test-each` (`compiler/src/testbatch.rs`, `filememo.rs`),
which `firn test` uses: a speed rule that does not depend on the load of the machine.
