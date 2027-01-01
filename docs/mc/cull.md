# mc_cull -- frustum + cave culling (lib/mc/mc_cull.fi)
* `cull_conn(pad, opaque, scratch)`: 15 bit face connectivity of one section (flood fill through non-opaque blocks of the 16^3 core of an mc_mesh padded array).
Files: `lib/mc/mc_cull.fi` (state) and `mc_cull_{conn,table,sort,walk,graph}.fi`. The stream searches the graph in steps (`cull_set_budget`) while the previous one stands in.

* `cull_run(cull, cam, dist, setback)`: BFS from the camera section over face neighbours; step out of face f only if an entry face i has conn(i,f), the neighbour touches the frustum and (setback) the step does not reverse an earlier step. Nodes are re-queued when entry faces grow or the step history shrinks, so the result is order independent. Unknown sections (never meshed / not loaded) are open. Result `c.out` front to back (same order as mc_render_world). `cull_run_frustum` = frustum only (the "before").
* Test `tests/2772_mc_cull.fi`: 36 poses in `mc_terrain` (hills + tunnels + caverns): image with culling == image of all frustum sections (byte identical) with and without the set-back rule; a graph with every conn 0 gives different images (counter-check). Run: `bash tools/mc/cull/run.sh`.
* Fixture trap found: a camera inside a solid block (block coordinate by truncation instead of floor) makes any culler look wrong.
* NOT done: Measurements (sections/frame), see docs/mc/stream.md "Open".

Note (mc_stream, 12.10.): with the set-back rule one of 12 random poses in tests/2773 hid a visible section; mc_stream defaults to setback = false (exact, byte-identical images).

Caching (r301): `cull_graph` (search without frustum, front to back) is rebuilt only when the camera section, the
distance or a connectivity changes; `cull_view` + `cull_view_test` retest the frustum per column only when the view
changes. `cull_run_graph` = both; `cull_run` = plain frustum BFS.
