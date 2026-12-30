# vitals/dig

Survival digging. `dig_progress.fi` counts the time on the server and shows cracks to others, `block_break.fi` takes the block out
(drops only with a fitting tool, effort, ore experience). Entry point: `play/play_dig.fi` handle_dig; tool speeds come from the loot book (`ServerVersion.dig_data`).

Tests: `tools/mc/server/vitals_run.sh dig`.
