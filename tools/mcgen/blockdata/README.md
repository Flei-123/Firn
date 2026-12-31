# blockdata
`gen.sh <763|777>` starts the real server classes, dumps the behaviour facts of every block state (`BlockDump.java`; calls that differ per version in
`vNNN/BlockApi.java`) and writes `lib/mc/vNNN/mc_bdata_vNNN.fi`. Reader: `lib/mc/mc_bdata.fi`. Test: `tests/6655_mc_bdata.fi`.
