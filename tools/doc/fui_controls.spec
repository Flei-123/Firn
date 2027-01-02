# Source of docs/fui/controls.md (tools/doc/fui_catalog.py). Every exported function of lib/fui/app.fi and
# lib/fui/appctl.fi must appear exactly once: as a control, in a "+" line, or in the [host] section.
#
#   == Section title            a chapter
#   @ path/to/golden.png        picture of the chapter (repo path, repeatable)
#   control | one line | call   `control` is module.function, `call` compiles (gate) with `a`, the callbacks
#                               of tools/doc/fui_catalog.py and the ids declared by earlier calls of the chapter
#   + names                     further calls that belong to the control above

== Window and program
app.window | Creates the window; do this first. | let w: *mut app.App = app.window("Title", 480, 320)
+ app.run app.quit app.set_close_guard app.set_min_size app.min_width app.min_height app.audit app.root
app.set_dark | Switches between the light and the dark theme. | app.set_dark(a, true)
+ app.set_look app.app_theme app.follow_host app.set_text_scale app.set_insets app.set_root_pad app.inset
+ app.reset_content appctl.reset_controls
+ app.set_language app.app_reduced_motion app.use_mono_face
app.set_data | Keeps your own pointer with the window; callbacks read it back. | app.set_data(a, 0 as u64)
+ app.data

== Text and buttons
@ tools/fui/golden/gallery-light.png
app.label | A line of text; long text wraps. Size 0 is the default. | let id: usize = app.label(a, "Hello", 0)
+ app.set_text app.text app.set_number app.number app.set_text_mn app.set_text_align app.set_text_scoped app.touch_rotated app.load_text app.replace_all_text
app.button | A push button; the callback runs on click. | app.button(a, "Save", clicked)
+ app.node_set_click app.node_clear_click app.activated app.bind_action
app.entry | A one line text field; the argument is the hint. | let name: usize = app.entry(a, "Your name")
+ app.set_secret app.set_ime_next app.set_focus app.focus app.focused_field app.set_invalid app.text_caret app.set_text_caret app.text_char_box app.text_offset_at app.text_clip app.drop_focus app.rebuild_begin app.rebuild_end
app.textarea | A text field with several lines. | let note: usize = app.textarea(a, "Notes", 4)
+ app.textarea_big app.textarea_auto app.area_height_pt app.area_set_metrics app.lines_of app.append_text

== Containers and layout
@ tools/fui/golden/grid-light.png
app.column | A box that stacks its children; close it with end. | app.column(a); app.end(a)
app.row | A box that puts its children side by side. | app.row(a); app.end(a)
+ app.end app.open_box app.open_kind_box app.set_width app.style_node
app.grid_box | A box for appctl.grid_cell placement. | app.grid_box(a); app.end(a)
appctl.grid | A grid from column and row templates. | let g: usize = appctl.grid(a, "1fr 1fr", "auto"); app.end(a)
+ appctl.grid_cell appctl.grid_gap appctl.grid_pad appctl.grid_rtl appctl.grid_name
app.spacer | Empty room of a fixed size in points. | app.spacer(a, 8, 8)
app.separator | A horizontal hair line. | app.separator(a)
app.separator_v | A vertical hair line. | app.separator_v(a)
appctl.split_begin | Two panes with a draggable bar; split_mid between them, split_end after. | let s: usize = appctl.split_begin(a, true, 500, "Split", changed); let bar: usize = appctl.split_mid(a); appctl.split_end(a)
+ appctl.split_mid appctl.split_end appctl.split_ratio appctl.split_set_ratio appctl.split_limits appctl.split_hovered appctl.split_dragging

== Cards, badges and images
@ tools/fui/golden/gallery3-light.png
app.card | A raised box; close it with end. | app.card(a); app.end(a)
app.groupbox | A framed box with a title; close it with end. | app.groupbox(a, "Network"); app.end(a)
app.badge | A small coloured tag. | app.badge(a, "NEW")
app.image | A picture from a decoded image (fui.uiimage). | app.image(a, 0 as *mut uiimage.Image, 64, 64)
app.icon | A vector icon (fui.uisvg). | app.icon(a, 0 as *mut uisvg.Icon, 24, 24)
app.custom | A node you paint yourself. | app.custom(a, 0 as u32, 100, 40)
+ app.node_new app.on_pointer

== Check boxes, radios, sliders, drop-downs
@ tools/fui/golden/gallery2-light.png
appctl.checkbox | A check box. | let c: usize = appctl.checkbox(a, "Start with boot", false, changed)
+ appctl.checked appctl.set_checked appctl.set_enabled appctl.ripple_on
appctl.radio | A radio button; the same group number is exclusive. | appctl.radio(a, 1, "Light", true, changed)
appctl.toggle | An on/off switch. | appctl.toggle(a, "Wi-Fi", true, changed)
appctl.slider | A slider over a whole number range. | appctl.slider(a, "Volume", 0, 100, 40, changed)
+ appctl.value appctl.set_value appctl.set_unit
appctl.progress | A progress bar. | appctl.progress(a, "Download", 0, 100, 60)
appctl.spinbox | A number box with step buttons. | appctl.spinbox(a, "Count", 0, 99, 1, 5, changed)
appctl.dropdown | A drop-down list; fill it with dropdown_add. | let d: usize = appctl.dropdown(a, "Language", changed); appctl.dropdown_add(a, d, "English")
+ appctl.dropdown_add appctl.selected appctl.set_selected appctl.open_dropdown appctl.dropdown_is_open appctl.popup_rect

== Tabs and expanders
@ tools/fui/golden/gallery2-light.png
appctl.tabs | A tab bar; then tab for each page, tabs_end, and tab_page per page. | let t: usize = appctl.tabs(a); appctl.tab(a, t, "General", changed); appctl.tabs_end(a); appctl.tab_page(a, t); app.end(a)
+ appctl.tab appctl.tabs_end appctl.tab_page
appctl.expander | A section that opens and closes. | let x: usize = appctl.expander(a, "Advanced", false, changed); appctl.expander_body(a, x); app.end(a)
+ appctl.expander_body appctl.expanded appctl.set_expanded
appctl.accordion | Expanders that can be exclusive. | let acc: usize = appctl.accordion(a, "Help", true, changed); appctl.accordion_section(a, acc, "Start", true); app.end(a); app.end(a)
+ appctl.accordion_section appctl.accordion_is_open appctl.accordion_set appctl.accordion_open_count appctl.accordion_sections

== Menus, context menus, actions
@ tools/fui/golden/gallery2-light.png
appctl.menubar | A menu bar with Alt+letter; menu and menu_item inside, menubar_end after. | appctl.menubar(a); let m: usize = appctl.menu(a, "&File"); appctl.menu_item(a, m, "file.open", "Open", changed); appctl.menubar_end(a)
+ appctl.menu appctl.menu_item appctl.menu_check appctl.menu_sep appctl.menu_shortcut appctl.menu_enable appctl.menu_checked appctl.menu_set_checked appctl.open_menu_id appctl.menu_is_open appctl.menubar_end appctl.menu_set_label
appctl.popup_menu | A menu without a bar, for context_menu. | let pm: usize = appctl.popup_menu(a); appctl.context_menu(a, app.root(a), pm)
+ appctl.context_menu
app.on_context | Fills the context menu of one node when it opens. | app.on_context(a, app.root(a), provide)
+ app.on_context_global app.open_context app.context app.ctx_view app.std_edit
app.action_add | A named action that menus, shortcuts and assistants can call. | app.action_add(a, "app.save", "Save", action_run)
+ app.actions app.menu_manifest app.set_proxy_call app.set_locked

== Tooltips, dialogs, flyouts
@ tools/fui/golden/flyout-light.png
@ tools/fui/golden/teachingtip-light.png
appctl.tooltip | Help text that appears after a short hover. | appctl.tooltip(a, app.root(a), "Output volume")
+ appctl.tooltip_shown
appctl.message | A modal message with an OK button. | appctl.message(a, "Saved", "The file was saved.", answered)
+ appctl.dialog_open appctl.dialog_text appctl.dialog_answer appctl.dialog_rect
appctl.confirm | A modal yes/no question. | appctl.confirm(a, "Delete?", "This cannot be undone.", answered)
appctl.input | A modal question with a text field. | appctl.input(a, "Rename", "New name", "draft", answered)
appctl.flyout | A small panel next to a node. | let f: usize = appctl.flyout(a, "More", changed); appctl.flyout_anchor(a, f, app.root(a))
+ appctl.flyout_anchor appctl.flyout_text appctl.flyout_action appctl.flyout_side appctl.flyout_light appctl.flyout_open
+ appctl.flyout_close appctl.flyout_enter appctl.flyout_is_open appctl.flyout_reason appctl.flyout_picked appctl.flyout_dir
+ appctl.flyout_rect appctl.flyout_part_rect appctl.flyout_part_node appctl.flyout_focus appctl.flyout_event
appctl.teaching_tip | A flyout that points out a feature. | appctl.teaching_tip(a, "Tip", changed)

== Lists and tables
@ tools/fui/golden/table-light.png
app.list | A list of rows; add them with list_item, close with end. chosen returns the row node. | let l: usize = app.list(a); app.list_item(a, "", "Report", "Today", "", clicked); app.end(a)
+ app.list_item app.chosen
app.vlist_new | A virtual list: only visible rows are built, for thousands of rows. | app.vlist_new(a, "Rows", 300, 200, 1000, fill_row, 0 as u64)
+ app.vlist_model app.vlist_set_count app.vlist_changed app.vlist_selected app.vlist_select app.vlist_set_row_selected app.vlist_set_row_pt
+ app.vlist_set_bar_pt app.vlist_tap_rel_x app.vlist_on_pick app.vlist_on_activate app.vlist_on_long app.vlist_on_sort
+ app.vlist_moving app.tick_flings app.vlist_forget_click
appctl.table | A table with sorting and cell editing. | let tb: usize = appctl.table(a, "Files", 400, 200, 2, changed); appctl.table_col(a, tb, 0, "Name", 200, true); appctl.table_add_row(a, tb)
+ appctl.table_col appctl.table_row_header appctl.table_caption appctl.table_add_row appctl.table_set appctl.table_cell appctl.table_rows appctl.table_cursor_row
+ appctl.table_cursor_col appctl.table_set_cursor appctl.table_event appctl.table_event_row appctl.table_event_col
+ appctl.table_sort appctl.table_sort_col appctl.table_sort_desc appctl.table_editing appctl.table_edit_text
+ appctl.table_cell_rect appctl.table_begin appctl.table_commit appctl.table_cancel appctl.table_edit_caret appctl.table_edit_anchor

== Toolbar
@ tools/fui/golden/toolbar-light.png
appctl.toolbar | Buttons that fold into a "more" menu when narrow. | let bar: usize = appctl.toolbar(a, "Edit"); appctl.toolbar_item(a, bar, "Copy", 0 as u32, clicked); appctl.toolbar_end(a, bar)
+ appctl.toolbar_item appctl.toolbar_end appctl.toolbar_width appctl.toolbar_folded appctl.toolbar_is_folded
+ appctl.toolbar_open appctl.toolbar_set_open appctl.toolbar_more

== Rating, segments, chips, placeholders, charts, pager
@ tools/fui/golden/display-light.png
appctl.rating | Stars, optionally half stars. | appctl.rating(a, "Score", 5, true, 6, changed)
+ appctl.rating_value appctl.set_rating_value
appctl.segmented | A row of exclusive segments. | let sg: usize = appctl.segmented(a, "Range", 240, changed); appctl.segment_add(a, sg, "Day")
+ appctl.segment_add appctl.segmented_selected appctl.set_segmented_selected
appctl.chips | Selectable or closable tags. | let ch: usize = appctl.chips(a, "Tags", 300, 40, changed); appctl.chip_add(a, ch, "Rust", true)
+ appctl.chip_add appctl.chip_count appctl.chip_selected appctl.chip_changed appctl.chip_was_removed
appctl.skeleton | A shimmering placeholder while data loads. | appctl.skeleton(a, 200, 60, 3)
+ appctl.skeleton_on
appctl.chart | A line or bar chart. | appctl.chart(a, "Load", 0 as u32, 200, 100)
+ appctl.chart_set
appctl.pager | Swipeable pages that you paint. | appctl.pager(a, "Photos", 3, 300, 200, paint_page, changed)
+ appctl.pager_page appctl.pager_show

== Property grid and bottom sheet
@ tools/fui/golden/sheetgrid-light.png
appctl.propgrid | A name/value grid with inline editing (rows: fui.controls.ctl_propgrid PgRow). | appctl.propgrid(a, "Properties", 300, 200, 0 as *mut ctl_propgrid.PgRow, 0, changed, changed)
+ appctl.propgrid_event appctl.propgrid_row appctl.propgrid_selected appctl.propgrid_select appctl.propgrid_top
+ appctl.propgrid_set_top appctl.propgrid_label_pm appctl.propgrid_inline appctl.propgrid_cell appctl.propgrid_row_rect
+ appctl.propgrid_editing appctl.propgrid_edit_text appctl.propgrid_commit appctl.propgrid_cancel appctl.propgrid_refresh
appctl.sheet_setup | A bottom sheet; show it with sheet_show. | appctl.sheet_setup(a, "Details", true, paint_sheet, changed)
+ appctl.sheet_snaps appctl.sheet_dismiss appctl.sheet_on_pointer appctl.sheet_show appctl.sheet_hide appctl.sheet_snap
+ appctl.sheet_visible appctl.sheet_height appctl.sheet_body appctl.sheet_handle appctl.sheet_node appctl.sheet_describe
+ appctl.sheet_item appctl.sheet_item_rect

== Range slider
@ tools/fui/golden/rangeslider-light.png
appctl.range_slider | Two thumbs that select a range. | appctl.range_slider(a, "Price", 300, 0, 100, 1, 20, 80, changed)
+ appctl.range_lo appctl.range_hi appctl.set_range_values appctl.range_focus_thumb

== Spinner, breadcrumb, info bar, stepper
@ tools/fui/golden/status-light.png
appctl.spinner | A busy indicator. | appctl.spinner(a, "Loading", 32)
+ appctl.spinner_on appctl.spinner_is_on
appctl.breadcrumb | A path of clickable steps. | let bc: usize = appctl.breadcrumb(a, "Path", 300, changed); appctl.breadcrumb_add(a, bc, "Home")
+ appctl.breadcrumb_add appctl.breadcrumb_clear appctl.breadcrumb_event
appctl.infobar | An inline message with an optional action. | appctl.infobar(a, 0 as u32, "Update ready", "Restart to finish.", 360, changed)
+ appctl.infobar_action appctl.infobar_closable appctl.infobar_event appctl.infobar_open appctl.infobar_show
appctl.stepper | Numbered steps of a wizard. | let st: usize = appctl.stepper(a, "Setup", 360, changed); appctl.stepper_add(a, st, "Account")
+ appctl.stepper_add appctl.stepper_current appctl.stepper_set

== Date, navigation, tree
@ tools/fui/golden/navdate-light.png
appctl.datepicker | A calendar for one day or a range. | appctl.datepicker(a, "Date", 2026, 11, 1, false, changed)
+ appctl.datepicker_start appctl.datepicker_end appctl.datepicker_month appctl.datepicker_cursor appctl.datepicker_complete
+ appctl.datepicker_set appctl.datepicker_event appctl.datepicker_day_rect appctl.datepicker_arrow_rect appctl.datepicker_limits
appctl.navview | A navigation pane with sections and badges. | let nv: usize = appctl.navview(a, "Main", 300, changed); appctl.navview_add(a, nv, 0, "Home", 0)
+ appctl.navview_add appctl.navview_add_at appctl.navview_header appctl.navview_selected appctl.navview_select
+ appctl.navview_set_mode appctl.navview_follow appctl.navview_toggle appctl.navview_open appctl.navview_mode
+ appctl.navview_event appctl.navview_hamburger_rect appctl.navview_item_rect
appctl.tree | A tree with expandable nodes. | let tr: usize = appctl.tree(a, "Folders", 240, 200, changed); appctl.tree_add(a, tr, 0, "Documents", true)
+ appctl.tree_add appctl.tree_label appctl.tree_count appctl.tree_visible appctl.tree_selected appctl.tree_select
+ appctl.tree_is_open appctl.tree_set_open appctl.tree_event appctl.tree_item_rect

== Time picker, combo box, timeline
appctl.timepicker | Hours and minutes. | appctl.timepicker(a, "Alarm", 200, 7, 30, 5, true, changed)
+ appctl.timepicker_hour appctl.timepicker_minute appctl.set_time
appctl.combobox | A text field with a filtered list. | let cb: usize = appctl.combobox(a, "Fruit", changed); appctl.combobox_add(a, cb, "Apple")
+ appctl.combobox_add appctl.combobox_open appctl.combobox_close appctl.combobox_is_open appctl.combobox_results
+ appctl.combobox_picked appctl.combobox_active appctl.combobox_row_text appctl.combobox_list_node appctl.combobox_item_node
+ appctl.combobox_row_rect appctl.combobox_rect appctl.combobox_count appctl.combobox_top
appctl.timeline | Keyframe animation driven by the window clock. | let tl: usize = appctl.timeline(a); appctl.timeline_play(a, tl)
+ appctl.timeline_ref appctl.timeline_play appctl.timeline_pause appctl.timeline_stop appctl.timeline_value
+ appctl.timeline_playing appctl.timeline_finished appctl.timeline_reduced

== Window size classes
appctl.on_size_class | Runs when the window changes between compact, medium and expanded. | appctl.on_size_class(a, size_changed)
+ appctl.size_class appctl.height_class appctl.nav_mode appctl.size_columns appctl.size_dp_width appctl.size_changes app.on_size

== Drag and drop
@ tools/fui/golden/dnd-light.png
appctl.dnd_source | Makes a node draggable. | appctl.dnd_source(a, app.root(a), 1 as u32, 1 as u32)
+ appctl.dnd_target appctl.dnd_on_start appctl.dnd_on_drop appctl.dnd_ghost appctl.dnd_busy appctl.dnd_cancel
+ appctl.dnd_effect appctl.dnd_from appctl.dnd_from_row appctl.dnd_to appctl.dnd_gap appctl.dnd_zone appctl.dnd_to_row
+ appctl.dnd_drops appctl.dnd_keyboard

== Keyboard, input methods, timers
app.set_keys | Sees keys and characters before the controls do. | app.set_keys(a, ud, key_pressed, app.no_keys)
+ app.on_edit app.on app.no_keys app.ud_of app.from_ud app.set_wheel app.set_motion app.set_ime_sink app.pointer_mods
app.set_pump | Waits on your own file descriptor and runs a step: the way to do background work. | app.set_pump(a, 0 as u64, pump_fd, pump_ms, pump_step)
+ app.set_extra_wake app.set_window_hooks app.set_pre_open app.set_clock_us app.mono_us

[host]
# Used by the platform hosts (lib/@*/fui/apphost.fi), the test programs and controls built into the library.
+ app.app_attach app.app_paint app.app_key app.app_char app.app_press app.app_hook app.app_act app.app_done
+ app.app_host app.app_hooks app.app_entry_buf app.app_entry_box app.app_scene app.app_sheet app.app_ctx
+ app.set_ctl app.set_ctl_edit app.set_ctl_popup app.ctl_ready app.ctl_data app.ax app.extra_wake_tick app.extra_wake_wait app.frame_wait_ms
+ app.frame_phase app.frame_stats_on app.frame_stats_reset app.frame_stat app.refresh_hz app.rot_only_frames app.partial_frames app.repaint_shrink app.fit_stat
