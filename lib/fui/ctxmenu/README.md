# lib/fui/ctxmenu

The model of a context menu: what is in it, which entry is focused, what runs.
It draws nothing; `lib/fui/menuview.fi` makes it visible.

## Entry point

`lib/fui/ctxmenu.fi` (`import fui.ctxmenu`) is the only public face. Code outside
this folder does not import the files here.

## Files

| File | Responsibility |
|------|----------------|
| `ctxmenu_model.fi` | constants, item pool, menu record |
| `ctxmenu_providers.fi` | registering providers, extensions and hooks |
| `ctxmenu_collect.fi` | what a provider may add, selection rule |
| `ctxmenu_manifest.fi` | entries from a plugin manifest |
| `ctxmenu_build.fi` | merging the collected entries into the menu |
| `ctxmenu_request.fi` | the request and its announcements |
| `ctxmenu_items.fi` | read access to the built menu |
| `ctxmenu_state.fi` | focus, open submenus, closing, hover timing |
| `ctxmenu_input.fi` | activation, keys, type-ahead |
| `ctxmenu_place.fi` | where a menu and its submenus go |

## Tests

`tools/fui/ctxmenu_main.fi` (model), `tools/fui/menuview_main.fi` (picture),
`tools/fui/ctxlive.py` (live X11). Contract: `docs/CONTEXT-MENUS.md`.
