# lib/fui/app

The code behind `fui.app`, "a window in ten lines". Programs, hosts
(lib/@*/fui/apphost.fi) and the rest of fUi import `fui.app`
(lib/fui/app.fi, the public door), never these modules directly, so the
pinned toolchains of Certus and OrientOS keep seeing one API. A new public
function needs an export and a forwarder there, and an entry in
tools/doc/fui_controls.spec.

| module | what it does |
|---|---|
| app_state | constants and the window state (`App`, `VlSlot`, `CtxApp`) |
| app_init | the blank `App`: no-op callbacks, empty slots, size |
| app_a11y_act | what a screen reader bridge may do with a node (AT-SPI, web ARIA) |
| app_window | creating, running and auditing a window |
| app_settings | quit, user data, pump, look, close guard, minimum size |
| app_insets | safe area, root padding, text scale of the host |
| app_host_side | activation, done, painter attach, parts for hosts |
| app_events | root node and event handlers on nodes |
| app_containers | rows, columns, grids, cards, separators |
| app_widgets | labels, buttons, custom nodes, pictures, per-node style |
| app_list | lists of rows |
| app_node | current container, own text copy, per-node style rule |
| app_tables | per-node tables: click handler, text length, wrapped flag |
| app_fields | which text slot has the focus or lies under a point |
| app_field_flags | secret, keyboard "Next", focus, invalid |
| `app_field_keep.fi` | the editor of one text field, taken out of the window and given to a new one |
| `app_carry.fi` | `rebuild_begin` / `rebuild_end`: focus, hover, drag, fields, scroll position and open list survive a rebuild (`tools/fui/pagecarry_main.fi`) |
| app_entry | creating text fields and text areas |
| app_area | height of text areas, growing areas |
| app_area_touch | finger pan and fling of text areas (the router gesture, `fui.panscroll`) |
| app_entry_draw | painting a text field |
| app_text | reading and writing the text of nodes |
| app_keys | keys and characters from the host |
| app_pointer | pointer and wheel from the host. A finger focuses a field only on a tap or a long press (`lib/plat/fingertap.fi`, `control.finger_down` / `finger_tap`; test `tools/fui/touchfocus_main.fi`) |
| app_ime | phone keyboard and input method |
| app_input_hooks | hooks for dialogs, own controls and appctl |
| app_shortcuts | unused keys run an action |
| app_menu | actions and context menus |
| app_menu_edit | the standard edit entries of text fields |
| app_menu_select | row selection and long press for menus |
| app_vlist | virtual list nodes and their program-facing API |
| app_vlist_input | keys, pointer and wheel of virtual lists |
| app_vlist_touch | finger pan and fling of virtual lists (the router gesture) |
| app_clock | monotonic microsecond clock (fixable in tests) |
| app_wake | window timer: flings and the extra program timer |
| app_frame | painting one frame |
| app_repaint | frames of a damaged rectangle (hover, press, spinner) |
| app_scene_repaint | paints only what differs from the last picture (value, text, theme changes) |
| app_clips | the page under one clip per rectangle, overlays on top |
| app_fit | wrapping labels wider than the window |
| app_stats | frame time statistics |

Tests: tools/fui/app_main.fi, vlistapp_main.fi, app*_main.fi (all registered
in tools/fui/run.sh). Partial repaint against full repaint, pixel for pixel:
tools/fui/scenerepaint_main.fi.
How much of the window each kind of frame touches (hover, press, animation, wheel): tools/fui/repaintarea_gate_main.fi;
in a real window on X11 / Wine / browser / Android: tools/fui/repaintarea_main.fi (counters: lib/fui/framearea.fi).
On the GPU painter the same rectangles are painted: its canvas target keeps the last frame (gpu_take_blank says when it cannot).
`FUI_TEST_GPU=1` runs both pixel gates on Vulkan, tools/fui/repaintarea_live.sh checks the window host's GPU path, and
tools/fui/repaintarea_bench.fi times whole against damage frames on a window's OpenGL.
