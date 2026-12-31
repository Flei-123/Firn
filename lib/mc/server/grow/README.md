# server/grow

Plants that turn into features: saplings (also squares of four), azalea, mangrove propagules, huge mushrooms and fungi.

`gw_grow.grow_install` (called from `sv_rs_host.rs_install`) fills `Rs.grow_tree`; random ticks and bone meal call it. The
blocks are placed by `gen/wgft_grower`, the same feature code that decorates new terrain, from the configured features in the
data directory (`tools/mc/wgen/extract_struct_data.sh`). `gw_species.fi` is the table of which plant grows into what.

Not modelled: the bees inside a bee nest.

Gate: `tools/mc/server/grow_run.sh` (against vanilla 1.20.1).
