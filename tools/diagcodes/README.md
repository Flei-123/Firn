# tools/diagcodes

Keeps the diagnostic codes complete and stable. The registry is
`lib/diagnostics/codes.tsv` (code, title, pattern; `{}` stands for any text).

- `run.sh`: gate check `diagnostics` (tools/gate/checks.list). Fails for a message
  literal of firnc0, a negative test or a borrow view test (`tools/safety/borrow/view_*`)
  of either compiler without a code, and for a
  code whose title differs from `codes.lock`.
- `driver_test.py FIRN FIRNC`: `firn mcp` over stdio, `firn fix`, `firn explain`
  (also part of `run.sh`).
- `check.py --add`: appends a line for every message that has none (add
  `--corpus <compiler>` for messages built at run time). Adding by hand is one line.
- `check.py --freeze`: records the meanings of new codes in `codes.lock`.

Two branches that add codes may pick the same number: the check reports
"two meanings"; give the later line the next free number.
- `explain_check.py FIRNC ..`: compiles both examples of every page in
  `lib/diagnostics/explain` (also part of `run.sh`).
