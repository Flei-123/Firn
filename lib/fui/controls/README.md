# lib/fui/controls/

The controls of fUi: one module per control or tight family. Every module is
named `ctl_*`, because firnc takes the module name from the file stem and the
namespace is flat (`slider`, `chart` or `pager` would collide with local names
and with `lib/db/pager.fi`).

## Callers

- `lib/fui/appctl/` (the controls of the ten-line app API)
- `lib/fui/` helpers: `a11y`, `scene`, `viewport`, `vlistview`, `colordlg`,
  `kita11y`, `ds_appcard`
- apps that paint immediately: `examples/jarvis_android/`, `tools/fui/*_main.fi`

## Widget-tree controls (paint a `widget.Widget`)

Shared rules: `render.draw_base` first, focus ring last, every colour from
theme / style, every length through `render.len_of`, state only via
`widget.w_state`.

| Module | Content |
|---|---|
| `ctl_anydraw` | `draw_any` / `draw_any_xf`: the dispatcher an application calls |
| `ctl_basicdraw` | the same for button, label, form controls and menus only |
| `ctl_widgetpart`, `ctl_rowpart` | shared parts, marks, labels; rows and cells |
| `ctl_buttonvariant` | secondary / primary / subtle button looks |
| `ctl_toggles` | check box, radio button, toggle switch |
| `ctl_slider`, `ctl_scrollbar`, `ctl_progressbar`, `ctl_dropdown` | slider, scrollbar, progress bar, drop-down face |
| `ctl_tabstrip`, `ctl_menu`, `ctl_tooltip`, `ctl_groupbox` | tabs, toolbar / menus / separator, tooltip, group box |
| `ctl_listview`, `ctl_table`, `ctl_treerows` | list, table, tree rows |
| `ctl_card`, `ctl_dialog`, `ctl_filedialog`, `ctl_colorpicker`, `ctl_datepicker` | card / badge, dialog frames, pickers |

## Immediate-mode controls (`*_draw` every frame, state kept by the caller)

Shared rules: one geometry for paint and hit test, only theme tokens, lengths
through `kit.ln`, right to left through `kit.rx`, motion from `dt_ms`.

| Module | Content |
|---|---|
| `ctl_kitpart`, `ctl_math`, `ctl_textutil`, `ctl_paneltext` | shared helpers |
| `ctl_rating`, `ctl_chips`, `ctl_segmented`, `ctl_skeleton`, `ctl_chart` | rating, chips, segmented control, skeleton, chart |
| `ctl_pagedots`, `ctl_pager` | page dots, carousel pager |
| `ctl_bottomsheet` | bottom sheet |
| `ctl_propgrid`, `ctl_propgrid_draw`, `ctl_propgrid_input` | property grid |
| `ctl_rangeslider` | range slider |
| `ctl_spinner`, `ctl_timepicker`, `ctl_breadcrumb`, `ctl_infobar`, `ctl_stepper` | spinner, time picker, breadcrumb, info bar, stepper |
| `ctl_calendar`, `ctl_calendar_draw` | calendar (day or range) |
| `ctl_navview`, `ctl_navview_draw`, `ctl_treeview` | navigation view, tree view |
| `ctl_flyout`, `ctl_flyout_input`, `ctl_flyout_draw` | flyout and teaching tip |

## Window glue (needs `fui.app`; only `appctl` calls it)

| Module | Content |
|---|---|
| `ctl_combobox`, `ctl_combobox_input`, `ctl_combobox_view` | editable combobox popup |
| `ctl_dragdrop`, `ctl_dragdrop_pointer`, `ctl_dragdrop_keys`, `ctl_dragdrop_draw` | drag and drop (state machine: `fui.dnd`) |
| `ctl_sizewatch` | size class watched over resizes (pure part: `fui.sizeclass`) |

## Pure models (no drawing, no theme)

`ctl_accordion`, `ctl_toolbarfit`, `ctl_celledit`, `ctl_insets`, `ctl_density`,
`ctl_textscale`, `ctl_tablecells` (table data and stable sort).

## Tests

`tools/fui/` (all in `run.sh`): `basewidgets`, `basiccontrols`, `datacontrols`,
`displaycontrols`, `sheetgrid`, `rangeslider`, `statuscontrols`,
`calendar_navview`, `flyout` (each `*_main.fi`); the app API twins `app<name>_main.fi`;
`tablex_main.fi`, `kita11y_main.fi`; pixel goldens `showcase.sh`.
`tools/fui/check_module_names.sh` fails if a module is named after a work round again.
