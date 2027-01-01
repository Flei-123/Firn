# lib/fui/ds_settings

The code behind `fui.ds_settings`, the settings rows. Programs and the rest of fUi import
`fui.ds_settings` (lib/fui/ds_settings.fi, the public door), never these modules directly.
A new public function needs a forwarder there.

| module | what it does |
|---|---|
| dsset_state | row ids and kinds, the `Panel` record, value access |
| dsset_frame | row frame, section heading, layout cursor, row accessibility |
| dsset_rows | plain, chevron, value, toggle, button rows |
| dsset_choice | combo rows and the open popup list |
| dsset_placed | fields and combos at a caller-chosen rectangle |
| dsset_slider | slider rows and dragging |
| dsset_group | collapsible groups, end of frame |
| dsset_focus | focused row, keyboard focus order |
| dsset_press | pointer press, release, activation |
| dsset_keys | keys and characters |

Segment, colour and text field rows: lib/fui/ds_settings_input.fi.
Tests: tools/fui/ds_settings_main.fi, ds_settings_input_main.fi, screenax_main.fi, atspiset_main.fi.
