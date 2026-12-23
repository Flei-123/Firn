# lib/fui/markdownview/

Implementation of the Markdown view (chat bubbles, document pages). The public
door is `lib/fui/markdownview.fi` (docs, export block, type aliases, one-line
forwarders); callers keep `import fui.markdownview`. Nothing here is meant to be
imported directly by apps.

Sub-modules have no export block (fully public); cross references are qualified
`module.name` and some imports are cyclic on purpose.

| Module | Responsibility |
|---|---|
| `mdv_model` | constants, `MdView`, `Item`, `ImgInfo`, link/meta records |
| `mdv_config`, `mdv_view` | create/free/style options; rects, callbacks, scroll, tick |
| `mdv_measure`, `mdv_line`, `mdv_inline` | layout state and widths; line breaking; inline content |
| `mdv_blocks`, `mdv_web`, `mdv_code`, `mdv_containers` | block layout (native, web style, code, lists and tables) |
| `mdv_draw`, `mdv_render` | painting of items; paint entry and selection highlight |
| `mdv_select`, `mdv_clip` | selection and hit testing; words, blocks, copy |
| `mdv_input`, `mdv_touch` | wheel, keys, mouse; touch gestures |

`lib/fui/kitmd*.fi` is a separate, smaller Markdown layout of the app kit and
`lib/docview` renders document files; neither shares code with this view.

Tests: `tools/fui/mdview_main.fi`, `mdvscroll_main.fi`, `mdextras_main.fi`,
`mdscroll_main.fi`, `mdedit_main.fi`, `touch_main.fi`, `anim_main.fi`.
