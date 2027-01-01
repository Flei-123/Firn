# lib/fui/appctl/

Implementation of the standard controls of the ten-line app API. The public
door is `lib/fui/appctl.fi` (export block + one-line forwarders); callers keep
`import fui.appctl`. Nothing here is meant to be imported directly by apps.

Pure move out of the former 9.6k-line `appctl.fi`: no logic change. Sub-modules
have no export block (fully public); cross references are qualified `module.name`
and some imports are cyclic on purpose.

| Module | Responsibility |
|---|---|
| `appctl_state` | shared state: constants, `Ctl`, entry table, focus/paint plumbing |
| `appctl_events` | host callbacks: key, char, pointer, action, paint |
| `appctl_check` | check box, radio group, toggle |
| `appctl_slider` | slider, progress bar, spin box |
| `appctl_drop`, `appctl_combobox` | drop-down list, combo box |
| `appctl_tabs`, `appctl_accordion` | tab pages / expander, accordion |
| `appctl_menus`, `appctl_tooltip`, `appctl_dialogs` | menu bar + popup menus, tooltips, message/confirm/input |
| `appctl_sink` | press ripple, popup sink of the host |
| `appctl_display`, `appctl_display_views`, `appctl_display_input` | rating and segmented (with the shared `W5` entry); chips, skeleton, chart, pager; their keys, pointer and paint |
| `appctl_panel_state`, `appctl_sheet`, `appctl_propgrid` | panel state (`W6` record), bottom sheet, property grid |
| `appctl_range_timeline` | range slider, timelines |
| `appctl_status`, `appctl_status_input` | spinner, time picker, breadcrumb, info bar, stepper |
| `appctl_navdate`, `appctl_navdate_api` | date picker, navigation view, tree |
| `appctl_dnd`, `appctl_sizeclass`, `appctl_grid`, `appctl_splitter`, `appctl_toolbar`, `appctl_flyout` | drag and drop, size class, grid, splitter node, toolbar, flyout / teaching tip |
| `appctl_table`, `appctl_table_input` | table: model + API, editor/keys/pointer/paint |

Tests: `tools/fui/appctl_main.fi`, `appctl2_main.fi`, `appw*_main.fi`,
`tablex_main.fi`, `appgrid_main.fi` and the other `tools/fui/*_main.fi` that import
`fui.appctl` (all run from `tools/fui/run.sh`, stages 18q and following).

Dialogs (`appctl_dialogs.fi`) draw their frame with `kit.modal_draw`; gate: `tools/fui/appdialog_main.fi`.
