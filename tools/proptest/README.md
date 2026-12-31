# tools/proptest

Gate of the property tests (`bash tools/proptest/run.sh`, listed in
`tools/gate/checks.list`).

* `cases/bugs.fi` + `bugs.minimal`: known bugs and the input each must shrink to
* `cases/correct.fi`: negative control, must stay green
* `cases/contracts.fi` + `contracts.minimal`: `--test-contracts`
* `cases/hang.fi`: time limit per input
* `report.py`: reads the JSON report
