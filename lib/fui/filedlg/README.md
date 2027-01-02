# lib/fui/filedlg/

Implementation of the fUi file dialog. The public door is `lib/fui/filedlg.fi`
(docs, export block, type aliases, one-line forwarders); callers keep
`import fui.filedlg`. Nothing here is meant to be imported directly by apps.

Paths are `fui.filepath` paths ("/..." or "X:/..."); home folder and drive
letters come from `plat.places`. Keys arrive through `app.set_keys`.

Sub-modules have no export block (fully public); cross references are qualified
`module.name` and some imports are cyclic on purpose.

| Module | Responsibility |
|---|---|
| `filedlg_state` | constants, `Dlg`, `Place`, `FilterCtx` |
| `filedlg_texts` | every shown or spoken string, looked up in the `fui.uistr` catalogue |
| `filedlg_base` | handles, sizes, colours, node flags, clock |
| `filedlg_status` | status line, name field texts |
| `filedlg_places`, `filedlg_history`, `filedlg_crumbs` | side bar places, back/forward, breadcrumbs |
| `filedlg_geometry` | list geometry, scrolling, hit tests |
| `filedlg_chrome`, `filedlg_rows` | painters: around the list, list header and rows |
| `filedlg_selection`, `filedlg_nav` | selection; navigation, sort, filter |
| `filedlg_accept`, `filedlg_edit` | accept/replace/cancel; new folder and path field |
| `filedlg_focus`, `filedlg_keyboard`, `filedlg_events` | tab order, keys, pointer and button callbacks |
| `filedlg_build`, `filedlg_create` | node tree; create, run, free |

Tests: `tools/dialog/filedlg_run.sh` (logic, timing, live on Xvfb; `filedlg_wine.sh`
for drive letters and long paths),
`tools/fui/hostmetrics_main.fi`, `tools/dialogd/dialogd_main.fi`.
