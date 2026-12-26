# lib/fui/scene

The described surface: a tree of nodes that is styled, measured, arranged and
drawn in separate passes.

## Entry point

`lib/fui/scene.fi` (`import fui.scene`) is the only public face. Code outside this
folder does not import the files here.

## Files

| File | Responsibility |
|------|----------------|
| `scene_model.fi` | node kinds, fixed limits, `Node` and `Scene` records |
| `scene_tree.fi` | building the tree: slots, limits, parent/child links |
| `scene_content.fi` | identity, classes, state and content of a node |
| `scene_flexprops.fi` | flex, spacing, margin and size properties |
| `scene_gridprops.fi` | grid and cell properties, grid spec pool |
| `scene_visibility.fi` | hidden, gone, clipped and faded nodes |
| `scene_geometry.fi` | view, rectangles, custom painters, geometry getters |
| `scene_cascade.fi` | style pass |
| `scene_sheetlayout.fi` | layout values of the stylesheet onto the node, and the program's values back when they go |
| `scene_measuring.fi` | measure pass |
| `scene_flexitems.fi` | flex items built from measured children |
| `scene_gridlayout.fi` | grid measure and layout |
| `scene_memocache.fi` | style, box and layout memo across frames |
| `scene_arrange.fi` | arrange pass |
| `scene_mirror.fi` | reflects the arranged children for a right-to-left language |
| `scene_painting.fi` | draw pass |
| `scene_paintkey.fi` | which nodes paint something else than in the last picture |
| `scene_hash.fi` | hashes of the structs a node is painted from, without padding |
| `scene_culling.fi` | ink bounds, skipping nodes outside the clip |
| `scene_hittest.fi` | hit testing, scroll panels, lookup by id |
| `scene_framerun.fi` | one whole frame and reports on a finished layout |

## Tests and gates

`tools/fui/scene_main.fi`, `tools/fui/gridnode_main.fi` and
`tools/fui/paragrow_main.fi` (a paragraph whose text grows gets wider),
`tools/fui/scenerepaint_main.fi` (partial repaint equals full repaint), run
through `tools/fui/run.sh`.

Gate: `python3 -I tools/fui/check_paint_hash.py` fails when a field of a painted struct does not reach the paint key.
