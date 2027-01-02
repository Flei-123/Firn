# border

Chunk post-processing (`lib/mc/server/world/postprocess.fi`) measured against a live vanilla 1.20.1 server.

- `border_gate.sh`: the gate (in `../../play/play.list`). `BORDER_LINES=100000` also prints every difference.
- `border_bot.cjs`: dumps the block states of the chunks around targets. `border_dump.cjs` reads the dumps.
- `border_diff.cjs`: all differences grouped by block pair. `border_check.cjs`: the verdict of the gate.

Only bar connections and flowing water are judged: other blocks of a live comparison depend on the order in which vanilla
decorates neighbouring chunks.
