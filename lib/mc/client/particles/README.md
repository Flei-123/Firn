# lib/mc/client/particles

Every particle of the 1.20.1 client (protocol 763). Entry point: `feature.install` (cl_features). Pictures and frame lists come
from the user's jar (`particles/*.json`, `textures/particle/`), drawing goes through `b.draw_quads`.

`spawn*.fi` = looks and start values per type, `tick.fi` = movement, `draw.fi` = quads, `packets.fi` / `events.fi` = what the
server causes, `ambient.fi` / `crumbs.fi` = what the client makes itself. Gate: `tools/mc/play/run_particles.sh`.
`MCPLAY_PARTICLES=0` switches them off, `MCPLAY_PARTICLE_LOG=1` prints counters once a second.
