# vitals/explosion

`explode.fi` is the one explosion: `blocks.fi` picks and breaks blocks, `exposure.fi` says how much of a body sees the blast.
`prime.fi` lights TNT (`prime_block` is the call for flint and steel and for redstone), `tnt.fi` the TNT entity (kind 6) and the
entity hurt hooks for crystals, items and orbs, `respawn_blast.fi` beds and anchors in the wrong dimension.
`tnt_block.fi` is the block behaviour (redstone), registered in `sv_block_kinds.fi`.

Tests: `tools/mc/server/vitals_run.sh blast`.
