# lib/mc/client/outline

The black outline and the break cracks follow the real block shape.

- `shape.fi` boxes of the picked block (collision boxes, own boxes for signs, banners, end portal, else model bounds).
- `edges.fi` edges of the union of those boxes, like the game's voxel shapes.
- `select.fi` draws them: CPU lines, thin boxes on GL and Vulkan. Callers: `cl_frame*.fi`, `cl_dig.fi` (cracks).
- Test: `tests/8020_mc_outline_edges.fi`.
