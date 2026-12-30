# vitals/spawn

Where players come back. `block_use.fi` is the right click on beds and respawn anchors (called by `sv_dig.fi` handle_place),
`spawn_point.fi` stores the point and moves a respawning player there, `block_props.fi` reads and changes block state properties.

Tests: `tools/mc/server/vitals_run.sh death` (bed; the anchor has none, it needs the nether).
