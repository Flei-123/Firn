# fUi app API

## fui.app

A WINDOW IN TEN LINES.

### `const NONE: usize`

### `const KEYX_F5: u32`

keys beyond editor.KEY_*: F5 (a host that forwards it uses this code)

### `const KEYX_INSERT: u32`

### `const KEYX_FN_BASE: u32`

### `const ENTRIES_MAX: usize`

### `const TEXT_CAP: usize`

### `const VL_MAX: usize`

virtual lists in one window (each is ONE scene node, whatever its row count)

### `struct App`

### `fn activated(a: *mut App) -> usize`

For library widgets built on the tree (file dialog): attach / remove a click handler of node `i`. The node whose activation (tap, Enter, space, screen-reader action) ran the click handler that is running now; NONE before the first one. A handler of type fn(*mut App) has no id parameter -- this is how a shared handler learns which node it was called for (lib/fui/mobile.fi uses it).

### `fn node_set_click(a: *mut App, i: usize, f: fn(*mut App))`

### `fn node_clear_click(a: *mut App, i: usize)`

### `fn focus(a: *mut App) -> usize`

Who has the keyboard (NONE = nobody).

### `fn focused_field(a: *mut App) -> usize`

The node of the text field that has the keyboard focus; NONE = no text field has it (a button may).

### `fn root(a: *mut App) -> usize`

The window's own column -- a node that every other node sits under, so a handler on it hears what happens anywhere in the window.

### `fn on(a: *mut App, node: usize, kinds: u32, f: fn(u64, *mut event.Ev) -> u32) -> bool`

POINTERS AND GESTURES. `on(a, node, kinds, handler)` lets `handler` hear the events of lib/fui/event.fi that happen on `node` or below it (they bubble): fn pinched(ud: u64, e: *mut event.Ev) -> u32 { let a: *mut app.App = ud as *mut app.App ... event.ev_scale(e), event.ev_angle(e) ... return event.H_GO } app.on(a, app.root(a), event.EV_PINCH_ALL | event.ev_bit(event.EV_TAP), pinched) `kinds` is a bit mask: event.ev_bit(event.EV_TAP), or the groups event.EV_POINTER_ALL, EV_PAN_ALL, EV_PINCH_ALL. The handler's answer is event.H_GO, H_STOP, H_STOP_NOW or H_PREVENT (|). `ud` is the App. Every pointer carries its id (event.ev_pid), type (ev_ptype: mouse, touch, pen) and ev_primary; a browser's pointerId and every Android finger arrive as such (r111). False when the handler table is full or the node is bad.

### `fn vlist_moving(a: *mut App) -> bool`

true while a list is still running out (a fling, a wheel tween): the window has to paint again

### `fn tick_flings(a: *mut App, now: i64) -> bool`

Run-outs are advanced by the window timer, never by the paint: a widget that is covered (on-screen keyboard) or scrolled away is not painted and would otherwise stay "moving" for ever. True = something moved that has no known rectangle, paint everything; the others noted their own.

### `fn set_extra_wake(a: *mut App, ud: u64, tick: fn(u64, i64) -> bool, wait: fn(u64, i64) -> i64)`

a63: register an extra timer (after the window exists). The window repaints when `tick` says so and wakes every `wait` ms. The same `tick` again replaces its entry; up to WAKES_MAX run side by side.

### `fn extra_wake_tick(a: *mut App, now: i64) -> bool`

the extra timers: true = paint again

### `fn extra_wake_wait(a: *mut App, now: i64) -> i64`

the extra timers: ms to the next tick (-1: none)

### `fn frame_wait_ms(a: *mut App) -> i64`

a48: a running list ticks at half a display frame (4 ms at 120 Hz), not a fixed 16 ms (that capped a 120 Hz screen at ~62 fps)

### `fn open_box(a: *mut App, dir: u32) -> usize`

### `fn row(a: *mut App) -> usize`

Widgets after this stand side by side, until `end`.

### `fn column(a: *mut App) -> usize`

Widgets after this stand one below the other, until `end`.

### `fn grid_box(a: *mut App) -> usize`

A GRID: the widgets after this sit in cells (tracks are set by appctl.grid, a cell by appctl.grid_cell), until `end`. Without a cell a child is placed automatically, row by row.

### `fn end(a: *mut App)`

Close the innermost row/column. The window itself cannot be closed so.

### `fn spacer(a: *mut App, w: usize, h: usize) -> usize`

Empty room of `w` x `h` design points.

### `fn open_kind_box(a: *mut App, kind: u32, dir: u32, pad: i64) -> usize`

A container drawn as a widget of kind `kind` (card, group box): its children stand inside it, until `end`. NONE when the window or the stack is full.

### `fn card(a: *mut App) -> usize`

A raised panel with a border; what follows stands in it (a column) until `end`.

### `fn groupbox(a: *mut App, title: str) -> usize`

A frame with a caption on its top line; what follows stands in it (a column) until `end`. The caption is pointed at, not copied.

### `fn separator(a: *mut App) -> usize`

A thin rule across the container (1 point high); `separator_v`: a rule down it (1 point wide).

### `fn separator_v(a: *mut App) -> usize`

### `fn custom(a: *mut App, kind: u32, w: usize, h: usize) -> usize`

A node of widget kind `kind` (widget.KIND_*) of `w` x `h` design points in the current container. NONE when the window is full.

### `fn badge(a: *mut App, s: str) -> usize`

A small status pill with the text `s`.

### `fn image(a: *mut App, img: *mut uiimage.Image, w: usize, h: usize) -> usize`

A picture of `w` x `h` design points (the image is not copied).

### `fn icon(a: *mut App, ic: *mut uisvg.Icon, w: usize, h: usize) -> usize`

A vector icon of `w` x `h` design points (the icon is not copied).

### `fn ax(a: *mut App) -> *mut a11y.A11y`

### `fn style_node(a: *mut App, id: usize, st: style.Style)`

A stylesheet rule for this one node (the setters of lib/fui/lay.fi that have a stylesheet property of the same meaning).

### `fn set_width(a: *mut App, id: usize, w: usize)`

A fixed width (design points) for one node of the window: a text field that is not the stock 240 wide, a label that lines up with its neighbours.

### `fn set_text_align(a: *mut App, id: usize, al: u32)`

Text alignment (style.ALIGN_*) of one text node: lay.fi uses it to make a label read like web text (start) instead of the window's centred default.

### `fn node_new(a: *mut App, kind: u32, s: str) -> usize`

A widget node of kind `kind` (widget.KIND_*) with the text `s` in the current container. Its size is the text's. NONE when the window is full.

### `fn label(a: *mut App, s: str, size: usize) -> usize`

A line of text. `size` in POINTS like tkinter's font=("Arial", 16): 1 pt = 4/3 design points (pixels at 96 dpi), so 16 is a 21 pixel font. 0 = the theme's text size.

### `fn set_text_mn(a: *mut App, on: bool)`

Read '&' in the texts of labels and buttons as a mnemonic marker ("&Save" shows "Save", Alt+S presses it; "&&" is a literal '&'). Off by default. Call BEFORE building the widgets.

### `fn button(a: *mut App, s: str, on_click: fn(*mut App)) -> usize`

A push button; `on_click(a)` runs on a click, on Enter and on the space bar while it has the focus.

### `fn list(a: *mut App) -> usize`

A LIST OF ROWS. The rows after this stand one below the other, until `end`: app.list(a) app.list_item(a, "folder", "Documents", "12 items", "3", open_docs) app.list_item(a, "pencil", "notes.txt", "2 KB", "", open_notes) app.end(a) Every row has a symbol on the left (a fui.ds_icons name, "" = none), its text, and on the right an optional detail text and badge ("" = none). A click on a row chooses it (one at a time) and runs its handler; the row under the mouse is highlighted (lib/fui/listrow.fi describes the look and the keys). Every row takes several of the scene.SCENE_MAX nodes; long lists use vlist_new.

### `fn list_item(a: *mut App, icon: str, text: str, detail: str, badge: str, on_pick: fn(*mut App)) -> usize`

One row in the open list. Returns its node. The texts are copied into the window, so they may be temporary. `on_pick(a)` runs when the row is clicked; `chosen(a, list)` then says which one it was.

### `fn chosen(a: *mut App, l: usize) -> usize`

The chosen row of a list (the node `list` returned), NONE if none.

### `fn entry(a: *mut App, hint0: str) -> usize`

A one-line text field; `hint` stands in it (dimmed) while it is empty.

### `fn textarea(a: *mut App, hint: str, rows: usize) -> usize`

A text area: several lines of text that wrap at the box and scroll, `rows` lines tall. Enter is a line break (Ctrl+Enter does nothing here); `text` / `set_text` read and write the whole text with its LF bytes. 4096 bytes at most. A text area counts against the same ENTRIES_MAX slots as `entry`.

### `fn textarea_big(a: *mut App, hint: str, rows: usize, cap: usize) -> usize`

### `fn textarea_auto(a: *mut App, hint: str, rows_min: usize, rows_max: usize) -> usize`

A text area that grows with its text: `rows_min` lines tall while it is empty (1 is allowed), one more row per line of text (wrapped lines count) up to `rows_max`, then it scrolls; it shrinks again when text is deleted. The height follows the line count of the previous frame (sync_areas), so a change shows one frame late. `textarea` itself keeps its fixed height.

### `fn area_height_pt(a: *mut App, rows: usize) -> usize`

r385: the design height of a text area of `rows` rows: the row follows the text scale (the font grows, so does the row), the padding does not. With the text scale at 1000 this is rows * AREA_ROW_PT + AREA_PAD_PT as before.

### `fn area_set_metrics(a: *mut App, id: usize, row_pt: usize, pad_pt: usize)`

a64: own row height / padding (pt) for one text area, e.g. the web composer (24 / 14); applied on the next frame

### `fn lines_of(a: *mut App, id: usize) -> *mut textarea.Lines`

The line layout of a text area (textarea.ta_line_count, ta_scroll_y ...); 0 when `id` is not a text area. Valid after the first frame.

### `fn set_text(a: *mut App, id: usize, s: str)`

### `fn set_text_scoped(a: *mut App, id: usize, s: str)`

r459: set_text for a timer / pump callback: only the ink rectangle of the node is repainted (a fps label that changes once a second no longer repaints the window). If the new text changes the layout, the partial paint notices (layout_stable) and paints everything. Falls back to a full repaint when the node's ink bounds are not known.

### `fn load_text(a: *mut App, id: usize, s: str)`

set_text for a freshly loaded document: undo must not bring back the previous one.

### `fn replace_all_text(a: *mut App, id: usize, needle: str, with: str) -> usize`

Replace all matches in a text field as one undo step; returns how many.

### `fn touch_rotated(a: *mut App, id: usize)`

r444: node `id` (which only rotates, e.g. a spinner) changed its angle inside a timer / pump callback: repaint ONLY the square it turns in, not the window. Falls back to a full repaint when the node does something else than rotate. Call it instead of relying on the pump's "something happened" repaint; other changes in the same callback (set_text ...) still repaint everything.

### `fn append_text(a: *mut App, id: usize, s: str)`

Add `s` to the end of the text of a label or a button.

### `fn text(a: *mut App, id: usize) -> str`

The text of a label, a button or a text field. It is a view: it stays valid until the text is changed.

### `fn text_caret(a: *mut App, id: usize, caret: *mut usize, anchor: *mut usize) -> bool`

The caret and the selection anchor (byte offsets) of a text field; false for a node that is not one. For the accessibility bridge (AT-SPI Text).

### `fn set_text_caret(a: *mut App, id: usize, anchor: usize, caret: usize) -> bool`

Put the caret at byte offset `caret` and the anchor at `anchor` (equal = no selection).

### `fn set_number(a: *mut App, id: usize, v: i64)`

### `fn number(a: *mut App, id: usize) -> i64`

The text of a node read as a whole number (0 when it is none).

### `fn set_clock_us(us: i64)`

### `fn mono_us() -> i64`

### `fn vlist_new(a: *mut App, name: str, w: usize, h: usize, n: usize, src: fn(u64, usize, *mut vlist.VRow), ud: u64) -> usize`

A virtual list of `w` x `h` design points in the current container with `n` rows. `src(ud, i, &row)` fills in row i (and column row.col of a table). `name` is the list's accessible name (pointed at, not copied). Returns the node (the id of all vlist_* calls); NONE when the window or VL_MAX is full.

### `fn vlist_model(a: *mut App, id: usize) -> *mut vlist.Vlist`

The model of list `id` (columns, multi-select, heights ...); 0 when `id` is no virtual list.

### `fn vlist_forget_click(a: *mut App, id: usize)`

Forget the last click of the list: the next click is never a double click. A drag (drag and drop) starts from a press, and press + drag + press again must not count as a double click.

### `fn vlist_set_count(a: *mut App, id: usize, n: usize)`

The row count changed (clears the selection).

### `fn vlist_changed(a: *mut App, id: usize)`

The rows or their order changed (after a sort, an edit): paint them again.

### `fn vlist_set_bar_pt(a: *mut App, id: usize, pt: usize)`

The scrollbar strip of the list in design points (0 = no strip: the rows use the full width, the bar is not drawn; the web mobile list has none either). Default: what viewport_new gives.

### `fn vlist_set_row_pt(a: *mut App, id: usize, pt: usize)`

The row height in design points (0 = the theme's row height).

### `fn vlist_selected(a: *mut App, id: usize) -> usize`

The focused row (the chosen one of a single-select list); NONE if none.

### `fn vlist_select(a: *mut App, id: usize, i: usize)`

Choose row `i` (NONE = nothing) and scroll it into view. Does not call `on_pick`.

### `fn vlist_set_row_selected(a: *mut App, id: usize, row: usize, on: bool) -> bool`

### `const CLIP_COPY: u32`

### `const CLIP_CUT: u32`

### `const CLIP_PASTE: u32`

### `fn text_char_box(a: *mut App, id: usize, from: usize, to: usize, out: *mut [i64; 4]) -> bool`

The box (x, y, w, h) around the bytes [from, to) on the line of `from`. false: `id` is no text field.

### `fn text_offset_at(a: *mut App, id: usize, x: f64, y: f64) -> usize`

The byte offset of the character under (x, y); NONE outside the text.

### `fn text_clip(a: *mut App, id: usize, op: u32, from: usize, to: usize) -> bool`

Copy, cut or paste on the bytes [from, to) through the field's editor, as Ctrl+C / X / V do. `paste` ignores `to` and inserts at `from`.

### `fn vlist_on_pick(a: *mut App, id: usize, f: fn(*mut App, usize, usize))`

`f(a, id, row)` runs when the USER changed the selection (click, arrows, typeahead).

### `fn vlist_tap_rel_x(a: *mut App, id: usize) -> f64`

a68: where the last pointer went down in the list, in px from the list's left edge (a pick callback can tell a tap on a row's left chevron from a tap on the row). 0 when the list is unknown.

### `fn vlist_on_activate(a: *mut App, id: usize, f: fn(*mut App, usize, usize))`

`f(a, id, row)` runs on Enter or a double click / double tap on a row.

### `fn vlist_on_long(a: *mut App, id: usize, f: fn(*mut App, usize, usize) -> bool)`

`f(a, id, row)` runs on a touch lift that did not move when the finger was held >= 500 ms or lifted in the right edge strip (46 pt) of the list. It returns true when it handled the gesture (the normal click is then skipped).

### `fn vlist_on_sort(a: *mut App, id: usize, f: fn(*mut App, usize, usize))`

`f(a, id, column)` runs when the user clicked a header cell. The sort column and direction are already set in the model (vl_sort_col / vl_sort_desc): sort your data, then `vlist_changed`.

### `fn actions(a: *mut App) -> *mut action.Actions`

The window's action registry (made on first use); null without memory.

### `fn context(a: *mut App) -> *mut ctxmenu.Ctxm`

The window's context-menu manager (providers, plugin entries, state).

### `fn ctx_view(a: *mut App) -> *mut menuview.MenuView`

The popup widget (menuview.fi), for a test or a program that sets bounds.

### `fn action_add(a: *mut App, id: str, label: str, f: fn(u64, *mut action.ActCtx)) -> usize`

DECLARE an action: id (a verb), label (catalog key or text, "&Copy" marks the mnemonic), handler `f(ud, cx)` where `ud` is the App. Returns its index in the registry (action.ACT_NONE when full).

### `fn on_context(a: *mut App, node: usize, f: fn(u64, *mut ctxmenu.ProviderCtx)) -> bool`

A PROVIDER for the node `node` and everything under it: it adds entries (ctxmenu.pc_add ...) when a menu is requested there. false when the node is bad or the table is full.

### `fn on_context_global(a: *mut App, f: fn(u64, *mut ctxmenu.ProviderCtx)) -> bool`

A PROVIDER for every request in the window.

### `fn open_context(a: *mut App, node: usize) -> bool`

OPEN THE MENU OF `node` from the program (source API): at the node's lower left corner. true = a menu is open.

### `fn bind_action(a: *mut App, node: usize, act: usize) -> bool`

BIND an element to an action (the element's DEFAULT ACTION): a click or Enter on it runs the action, and so does the screen reader's "activate" and the bus's "press this" (action.act_run_node). The element is a node (a button, a list row ...).

### `fn set_locked(a: *mut App, on: bool)`

THE SCREEN LOCK (OrientOS lockseal): while locked no menu opens and an open one closes -- nothing may stand above the lock.

### `fn menu_manifest(a: *mut App, owner: str, text: str) -> usize`

ENTRIES OTHER PROGRAMS OR PLUGINS ADD (ctxmenu.ctx_manifest_load): one `menu <verb> on <tag> [prio N] [level L] "<label>"` per line; `text` must outlive the window. Returns how many entries were taken in.

### `fn set_proxy_call(a: *mut App, f: fn(u64, str, str, *mut action.ActCtx))`

What running such an entry does: `f(ud, owner, verb, cx)`, `ud` the App's pointer (on OrientOS: a call on the action bus).

### `fn set_language(a: *mut App, lang: str)`

"en", "de" or "ar": the language of every built-in text (fui.uistr, all windows); Arabic also lays the window out right to left.

### `fn std_edit(a: *mut App)`

THE STANDARD ENTRIES FOR EVERY TEXT FIELD AND TEXT AREA of the window: Undo, Redo | Cut, Copy, Paste, Delete | Select all (English or German, `set_language`), with Ctrl+Z / Y / X / C / V / A. Call once.

### `fn set_keys(a: *mut App, ud: u64, key: fn(u64, u32, u32) -> bool, chr: fn(u64, u32, u32) -> bool)`

THE FIRST LOOK AT THE KEYBOARD (r177). A program with a control of its own (a list that is one node with its own painter) hears every key and every character BEFORE the text fields and the shortcuts do, whoever has the focus: `key(ud, key, mods)` with editor.KEY_* (and KEYX_F5), `chr(ud, cp, mods)` with the code point. true = taken. `ud` is passed back.

### `fn set_wheel(a: *mut App, ud: u64, f: fn(u64, f64, f64, f64, f64) -> bool)`

THE WHEEL WHERE NO SCROLL AREA IS (r177): `f(ud, x, y, nx, ny)` with the pointer and the notches (positive = down / right). true = something changed.

### `fn pointer_mods() -> u32`

THE POINTER FOR A CONTROL OF THE PROGRAM'S OWN (r177): `f(ud, kind, x, y)` hears every move, leave, press and release (fuiwirt.HOOK_*) with the pointer in device pixels. true = the picture changed (a hovered row of a list that is one node): paint again. Nobody else needs to know where the pointer is: `ptr_x` / `ptr_y` of the App stay where the last event put them.

### `fn set_motion(a: *mut App, ud: u64, f: fn(u64, u32, f64, f64) -> bool)`

### `fn on_key(a: *mut App, f: fn(*mut App, u32, u32) -> bool)`

### `fn on_pointer(a: *mut App, f: fn(*mut App, u32, f64, f64) -> bool)`

### `fn on_size(a: *mut App, f: fn(*mut App, usize, usize))`

### `fn on_edit(a: *mut App, f: fn(*mut App, usize))`

### `fn set_ctl(a: *mut App, ud: u64, key: fn(u64, u32, u32) -> bool, chr: fn(u64, u32, u32) -> bool, ptr: fn(u64, u32, f64, f64) -> bool, act: fn(u64, usize), paint: fn(u64, *mut render.Ctx, usize, usize), live: fn(u64) -> bool)`

Plug `ud` in: the handlers hear every event BEFORE the focused text field (key, chr, ptr: true = taken) and `act` hears every activated node AFTER the program's own handler. `paint` runs last in every frame, above the page and its menus.

### `fn set_ctl_popup(a: *mut App, popup: fn(u64, *mut usize) -> usize, reopen: fn(u64, usize, usize))`

For rebuilds (app.rebuild_begin): `popup` names the node whose list is open, `reopen` opens it on the new node.

### `fn set_ctl_edit(a: *mut App, f: fn(u64, usize))`

The plug also hears every text field AFTER its text changed by the user (typing, paste, cut): `f(ud, node)`. The program's own `on_edit` stays free.

### `fn app_ctx(a: *mut App) -> *mut render.Ctx`

### `fn ctl_ready(a: *mut App) -> bool`

### `fn ctl_data(a: *mut App) -> u64`

### `fn set_secret(a: *mut App, id: usize, on: bool)`

A text field shows dots instead of its text (a password). No effect on other nodes.

### `fn set_ime_next(a: *mut App, id: usize, on: bool)`

A text field whose on-screen keyboard shows "Next" instead of "Done" (Android; elsewhere no effect): the first fields of a form. The action key arrives as Enter (on_key); the program then calls set_focus on the next field.

### `fn set_focus(a: *mut App, id: usize)`

Give the keyboard focus to node `id` (a text field or a button); no effect on a node that cannot take it.

### `fn set_invalid(a: *mut App, id: usize, bad: bool)`

Ring the text field `id` in the error colour (true) or not (false): the text in it is not a valid value (yet).

### `fn drop_focus(a: *mut App)`

Nobody has the keyboard any more.

### `fn rebuild_begin(a: *mut App) -> *mut app_carry.Carry`

### `fn rebuild_end(a: *mut App, c: *mut app_carry.Carry)`

### `fn quit(a: *mut App)`

Close the window (from a callback). In the browser the page goes blank.

### `fn set_data(a: *mut App, p: u64)`

Anything the program wants to reach from its callbacks.

### `fn data(a: *mut App) -> u64`

### `fn set_pump(a: *mut App, ud: u64, fd: fn(u64) -> i32, ms: fn(u64, i64) -> i64, step: fn(u64) -> bool)`

A SECOND THING THE WINDOW LOOP SERVES (fUi and the network in ONE thread). `fd` answers a descriptor that is readable while there is work (-1 = none), `ms(ud, wanted)` the longest sleep the pump allows (timers), `step(ud)` serves the work once and answers true when the picture may have changed. Most programs use lib/fui/looppump.fi, which does this for an async.loop. Call it before `run`. A browser page has its own loop: no effect there.

### `fn set_window_hooks(a: *mut App, ud: u64, opened: fn(u64, u64), hotkey: fn(u64, u32))`

THE WINDOW AND ITS HOTKEYS (lib/window/extras.fi): `opened(ud, win)` runs once when the native window is open (`win` = the *mut window.Window as u64: topmost, place_corner, fit_height, hotkey_set ...), `hotkey(ud, id)` hears window.EV_HOTKEY. Call it before `run`. A browser page has no such window: no effect there.

### `fn set_pre_open(a: *mut App, f: fn(u64))`

THE WINDOW BEFORE IT OPENS (opt-in GPU painting): `f(fx)` runs once, right before the native window is opened, with the *mut fuiwin.Window as u64. A program that wants FUI_GPU=1 (fUi painted on Vulkan, automatic CPU fallback) imports plat.fuiwinvk and passes `fuiwinvk.pre_open_env`: `app.set_pre_open(a, fuiwinvk.pre_open_env)`. The import stays in the PROGRAM on purpose (it makes the image dynamically linked; lib/fui stays static). Call it before `run`. A browser page has no such window: no effect there.

### `fn set_look(a: *mut App, f: fn(*mut theme.Theme, bool))`

### `fn set_dark(a: *mut App, dark: bool)`

Force light (false) or dark (true) instead of the system's choice.

### `fn set_close_guard(a: *mut App, ok: fn(*mut App) -> bool)`

### `fn use_mono_face(a: *mut App)`

### `fn set_min_size(a: *mut App, w: usize, h: usize)`

### `fn min_width(a: *mut App) -> usize`

### `fn min_height(a: *mut App) -> usize`

### `fn follow_host(a: *mut App, insets: bool, text: bool)`

THE HOST'S SAFE AREA AND TEXT SIZE (W44-c, opt-in; nothing changes unless a program asks). follow_host(a, insets, text): `insets` = the system bars over the window (taskbar, panel, status bar, notch; Win32 work area, X11 _NET_WORKAREA, Android WindowInsets) become PADDING on the root column; `text` = the user's text size (Windows Text size, GNOME text-scaling-factor, Android fontScale) multiplies the FONT sizes (theme.theme_set_text_scale). Both are read at open and on every theme/settings change. FUI_INSETS=l,t,r,b and FUI_TEXT_SCALE=1.25 override the system (tests, kiosks). Call before `run`. A browser page: no effect.

### `fn set_insets(a: *mut App, l: f64, t: f64, r: f64, b: f64)`

Put the insets (DEVICE pixels) on the root column: padding = the root pad (PAD, see set_root_pad) + the inset in design points. All zero = back to the plain root pad. The layout runs again on the next frame.

### `fn set_root_pad(a: *mut App, pad: i64)`

a68: the padding of the root column without the insets (design points). Default PAD. An edge-to-edge app (the Jarvis phone app) calls set_root_pad(a, 0) once: every later set_insets (keyboard, host bars) then gives padding = inset only, instead of PAD + inset (that put a 16 pt frame around the whole app after the first keyboard).

### `fn inset(a: *mut App, side: usize) -> f64`

The insets last given (0 left, 1 top, 2 right, 3 bottom), device pixels.

### `fn set_text_scale(a: *mut App, promille: usize)`

The text scale of this app by hand (per mille, 1000 = off): the same as the host's text size, for a program that has its own setting.

### `const FS_FRAMES: usize`

FRAME TIME (opt-in): how long painting one frame takes, in microseconds. frame_stats_on(true) starts the measurement; frame_stat(k) then reads the frames painted since the last frame_stats_reset(): FS_FRAMES count, FS_AVG_US mean, FS_MAX_US slowest, FS_SLOW number of frames over 16 ms (60 Hz budget). It is the paint (scene layout + draw into the painter), not the display's present.

### `const FS_AVG_US: usize`

### `const FS_MAX_US: usize`

### `const FS_SLOW: usize`

### `const FS_IV_P95_US: usize`

FRAME INTERVALS (time between two painted frames, microseconds; only gaps under 200 ms count -- an idle window is not a slow one): FS_IV_P95_US the 95th percentile (250 us buckets), FS_IV_MAX_US the longest.

### `const FS_IV_MAX_US: usize`

### `fn frame_phase(k: usize) -> i64`

### `fn frame_stats_on(on: bool)`

### `fn refresh_hz(a: *mut App) -> i64`

r426: the refresh rate (Hz) the host paces its frames on: the display's (Android: highest mode, X11: RandR), FUI_REFRESH_HZ, else 60. An app with its own animation timer should tick at (1000 / refresh_hz) / 2 ms or faster, NOT at a fixed 16 ms (that caps a 120 Hz screen at 62 fps).

### `fn frame_stats_reset()`

### `fn frame_stat(k: usize) -> i64`

### `fn fit_stat(k: usize) -> i64`

FIT_RUNS (0) / FIT_HITS (1): how often fit_labels ran / was skipped (since start)

### `fn rot_only_frames() -> i64`

How many frames took the paint-only path (tests, bench logs).

### `fn partial_frames() -> i64`

### `fn repaint_shrink(px: i64)`

### `fn app_paint(ud: u64, w: usize, h: usize)`

One frame of `w` x `h` device pixels into the attached painter.

### `fn app_key(ud: u64, key: u32, mods: u32) -> bool`

A key. true = a text field took it; false = it goes on to the host (Tab moves the focus, Enter presses the focused button).

### `fn app_char(ud: u64, cp: u32, mods: u32) -> bool`

A character (a code point). true = a text field took it.

### `fn app_press(ud: u64, x: f64, y: f64)`

A press at (x, y) -- only reported; focus and clicks stay the host's (the caret goes to the click through `app_hook`).

### `fn app_hook(ud: u64, kind: u32, x: f64, y: f64) -> bool`

### `fn set_ime_sink(a: *mut App, ud: u64, active: fn(u64) -> bool, pre: fn(u64, u64, usize, usize) -> bool, commit: fn(u64, u64, usize) -> bool, end: fn(u64), spot: fn(u64, *mut [f64; 3]) -> bool)`

### `fn app_entry_buf(ud: u64) -> u64`

The focused text field's buffer (a *mut textbuf.TextBuf as u64), 0 = no text field has the focus: the phone's on-screen keyboard types into it (lib/@linux/fui/apphost.fi, r114).

### `fn app_entry_box(ud: u64, out: *mut [f64; 4]) -> bool`

The focused text field's rectangle in device pixels (for a phone's keyboard); false = no text field has the focus.

### `fn app_host(a: *mut App) -> *mut fuiwirt.Host`

### `fn app_hooks(a: *mut App) -> u64`

### `fn app_theme(a: *mut App) -> *mut theme.Theme`

### `fn app_scene(a: *mut App) -> *mut scene.Scene`

### `fn app_sheet(a: *mut App) -> *mut sheet.Sheet`

### `fn app_reduced_motion(a: *mut App) -> bool`

the system asked for reduced motion (syspref.motion_apply put it on the transition registry)

### `fn app_attach(ud: u64, z: *mut painter.Painter)`

The painter the platform paints with is known: the render context.

### `fn app_act(ud: u64, i: usize)`

The host says node `i` was activated (click, Enter, space).

### `fn app_done(ud: u64) -> bool`

### `fn window(title: str, w: usize, h: usize) -> *mut App`

A window of `w` x `h` design points (at 96 dpi: pixels) titled `title`. Nothing is shown before `run`. Returns 0 only when there is no memory.

### `fn reset_content(a: *mut App)`

### `fn run(a: *mut App) -> i32`

Show the window and run until it is closed or `quit` is called. The answer is the exit code for `main` (0 = closed normally). In the browser `run` returns at once and the page lives on in the host.

### `fn audit(a: *mut App) -> i32`

THE ACCESSIBILITY AUDIT (r98, lib/fui/audit.fi) of the tree built so far: every operable node named, no duplicate key, no secret in the export. Returns 0 when everything holds. `run` does this by itself, WITHOUT opening a window, when the environment variable FUI_AUDIT is set (natively), prints one line and returns the result as the exit code -- that is how tools/fui/audit.sh checks every program of examples/fui/.

## fui.appctl

THE STANDARD CONTROLS IN THE TEN-LINE APP API.

### `const ANS_OK: u32`

the answers of a dialog

### `const ANS_CANCEL: u32`

### `const CTL_MAX: usize`

### `const OPT_MAX: usize`

### `const NONE: usize`

### `fn reset_controls(a: *mut app.App)`

Forgets every control of the window, before the content is built anew (app.reset_content).

### `fn checkbox(a: *mut app.App, text: str, on: bool, on_change: fn(*mut app.App, usize)) -> usize`

A check box with its text. `on_change(a, id)` runs after a click or the space bar.

### `fn radio(a: *mut app.App, group: usize, text: str, on: bool, on_change: fn(*mut app.App, usize)) -> usize`

A radio button of the group `group` (any number you pick; the buttons with the same one are exclusive). `on_change` runs for the button that BECAME selected.

### `fn toggle(a: *mut app.App, text: str, on: bool, on_change: fn(*mut app.App, usize)) -> usize`

A switch (on / off) with its text.

### `fn checked(a: *mut app.App, id: usize) -> bool`

### `fn set_checked(a: *mut app.App, id: usize, on: bool)`

### `fn set_enabled(a: *mut app.App, id: usize, on: bool)`

Enable or disable a control (a disabled one takes neither mouse nor focus).

### `fn slider(a: *mut app.App, name: str, lo: i64, hi: i64, init: i64, on_change: fn(*mut app.App, usize)) -> usize`

A horizontal slider over `lo ..= hi`, starting at `init`; `name` is what a screen reader says. Drag it, or use the arrows / Home / End / Page keys.

### `fn progress(a: *mut app.App, name: str, lo: i64, hi: i64, init: i64) -> usize`

A progress bar over `lo ..= hi`.

### `fn spinbox(a: *mut app.App, name: str, lo: i64, hi: i64, step: i64, init: i64, on_change: fn(*mut app.App, usize)) -> usize`

A number box over `lo ..= hi` changing by `step`: "-" and "+" at its ends, Up / Down / Page keys.

### `fn value(a: *mut app.App, id: usize) -> i64`

The value of a slider / progress / spin box in ITS units (lo ..= hi).

### `fn set_value(a: *mut app.App, id: usize, v: i64)`

### `fn set_unit(a: *mut app.App, id: usize, unit: str)`

The unit a screen reader says after the number of a slider or progress bar ("ms"); the text stays with the caller.

### `fn dropdown(a: *mut app.App, name: str, on_change: fn(*mut app.App, usize)) -> usize`

A drop-down list (not editable). Add the entries with `dropdown_add`; the first is chosen. `on_change(a, id)` runs when the user picks another one.

### `fn dropdown_add(a: *mut app.App, id: usize, text: str) -> bool`

Add an entry (its text must outlive the window). false when full.

### `fn selected(a: *mut app.App, id: usize) -> usize`

The index chosen in a drop-down / the selected tab (0 ..).

### `fn set_selected(a: *mut app.App, id: usize, k: usize)`

### `fn open_dropdown(a: *mut app.App, id: usize) -> bool`

### `fn dropdown_is_open(a: *mut app.App) -> bool`

### `fn popup_rect(a: *mut app.App, out: *mut [f64; 4]) -> bool`

The rectangle of the open list (x, y, w, h) in window pixels; false when none is open.

### `fn tabs(a: *mut app.App) -> usize`

Tabs: `tabs` opens the row of the tab buttons, `tab(a, text)` adds one each, `tabs_end` closes the row. The pages follow: `tab_page(a, group)` opens a column for the page of the next tab (close it with app.end). Returns the group (use it for `tab_page`).

### `fn tab(a: *mut app.App, group: usize, text: str, on_change: fn(*mut app.App, usize)) -> usize`

### `fn tab_page(a: *mut app.App, group: usize) -> usize`

the page of the next tab of the group: a column, close it with app.end

### `fn tabs_end(a: *mut app.App)`

### `fn expander(a: *mut app.App, title: str, open: bool, on_change: fn(*mut app.App, usize)) -> usize`

A header that shows / hides the body below it. `expander_body` opens the body column (close it with app.end).

### `fn expander_body(a: *mut app.App, id: usize) -> usize`

### `fn expanded(a: *mut app.App, id: usize) -> bool`

### `fn set_expanded(a: *mut app.App, id: usize, on: bool)`

### `fn menubar(a: *mut app.App) -> usize`

The row that holds the menu headers; close it with `menubar_end`.

### `fn menubar_end(a: *mut app.App)`

### `fn menu(a: *mut app.App, label: str) -> usize`

### `fn popup_menu(a: *mut app.App) -> usize`

A menu without a header: for context_menu or a menu the program opens itself. Returns its id.

### `fn context_menu(a: *mut app.App, node: usize, m: usize) -> bool`

Make the menu `m` the context menu of `node` (and everything inside it): right click, the menu key and Shift+F10 open it.

### `fn menu_item(a: *mut app.App, m: usize, id: str, label: str, on_select: fn(*mut app.App, usize)) -> usize`

An item: `id` is the action's verb (unique in the window), `label` its text ("&Open"; the letter after '&' is the mnemonic). `on_select(a, act)` runs when it is chosen -- by mouse, keyboard, mnemonic or shortcut. Returns the action index (the item's id), NONE when full.

### `fn menu_check(a: *mut app.App, m: usize, id: str, label: str, on: bool, on_select: fn(*mut app.App, usize)) -> usize`

An item with a tick; choosing it flips the tick, then calls `on_select`.

### `fn menu_sep(a: *mut app.App, m: usize) -> bool`

A line between two groups of items.

### `fn menu_shortcut(a: *mut app.App, act: usize, key: u32, mods: u32)`

The keyboard shortcut of an item: `key` is the capital letter (83 = 'S') or an action.SK_* key, `mods` is action.MOD_CTRL / MOD_SHIFT / MOD_ALT. It is shown in the menu and works anywhere in the window.

### `fn menu_set_label(a: *mut app.App, act: usize, label: str)`

`label` must stay valid; "" hides the item.

### `fn menu_enable(a: *mut app.App, act: usize, on: bool)`

Grey an item out (it neither shows as available nor runs).

### `fn menu_checked(a: *mut app.App, act: usize) -> bool`

### `fn menu_set_checked(a: *mut app.App, act: usize, on: bool)`

### `fn open_menu_id(a: *mut app.App, m: usize) -> bool`

Open the menu of the header `m` from the program (as Alt+letter does).

### `fn menu_is_open(a: *mut app.App) -> bool`

Is a menu of the bar open now?

### `fn tooltip(a: *mut app.App, id: usize, text: str) -> bool`

A tooltip for a control (or any node): it shows TIP_DELAY ms after the pointer came to rest on the node (or inside it) and goes away with the next move out of it, click, key or dialog.

### `fn tooltip_shown(a: *mut app.App) -> bool`

Is a tooltip showing now?

### `fn message(a: *mut app.App, title: str, text: str, on_answer: fn(*mut app.App, u32)) -> bool`

### `fn confirm(a: *mut app.App, title: str, text: str, on_answer: fn(*mut app.App, u32)) -> bool`

### `fn input(a: *mut app.App, title: str, prompt: str, initial: str, on_answer: fn(*mut app.App, u32)) -> bool`

`prompt` is the line above the field, `initial` the text in it (selected).

### `fn dialog_open(a: *mut app.App) -> bool`

### `fn dialog_text(a: *mut app.App) -> str`

The text of the input dialog (valid until the next change of it).

### `fn dialog_answer(a: *mut app.App, ans: u32)`

Answer the open dialog from the program (as a click on the button would).

### `fn dialog_rect(a: *mut app.App, part: u32, out: *mut [f64; 4]) -> bool`

The rectangle (x, y, w, h in window pixels) of a part of the open dialog: ANS_OK or ANS_CANCEL (a button) or 3 (the input field). false when it is not there. For tests and automation.

### `fn split_begin(a: *mut app.App, side_by_side: bool, ratio_pm: i64, name: str, on_change: fn(*mut app.App, usize)) -> usize`

Opens the container and pane A. `vertical` = panes side by side (the bar is vertical), as in splitter.fi splitter_new(false, ..); here `side_by_side` says it in plain words.

### `fn split_mid(a: *mut app.App) -> usize`

Ends pane A, adds the bar, opens pane B. Returns the bar node (the id of the control).

### `fn split_end(a: *mut app.App)`

### `fn split_ratio(a: *mut app.App, bar: usize) -> i64`

the ratio of the first pane in permille of the room both panes share

### `fn split_set_ratio(a: *mut app.App, bar: usize, pm: i64)`

### `fn split_limits(a: *mut app.App, bar: usize, min_a: i64, min_b: i64)`

smallest size of pane A and pane B in pixels

### `fn split_hovered(a: *mut app.App, bar: usize) -> bool`

### `fn split_dragging(a: *mut app.App, bar: usize) -> bool`

### `fn ripple_on(a: *mut app.App, on: bool)`

### `fn rating(a: *mut app.App, name: str, max: usize, half: bool, init: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn rating_value(a: *mut app.App, id: usize) -> usize`

The rating in steps (half stars count 1; whole stars count `spp`): 0 .. max * (2 if half stars else 1).

### `fn set_rating_value(a: *mut app.App, id: usize, v: usize)`

### `fn segmented(a: *mut app.App, name: str, wpt: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn segment_add(a: *mut app.App, id: usize, text: str) -> bool`

### `fn segmented_selected(a: *mut app.App, id: usize) -> usize`

The selected segment (0 based), or the count when none.

### `fn set_segmented_selected(a: *mut app.App, id: usize, k: usize)`

### `fn chips(a: *mut app.App, name: str, wpt: usize, hpt: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn chip_add(a: *mut app.App, id: usize, text: str, closable: bool) -> bool`

### `fn chip_count(a: *mut app.App, id: usize) -> usize`

### `fn chip_selected(a: *mut app.App, id: usize, k: usize) -> bool`

### `fn chip_changed(a: *mut app.App, id: usize) -> usize`

The chip that caused the last callback, and whether it was removed (it is gone from the list then).

### `fn chip_was_removed(a: *mut app.App, id: usize) -> bool`

### `fn skeleton(a: *mut app.App, wpt: usize, hpt: usize, lines: usize) -> usize`

### `fn skeleton_on(a: *mut app.App, id: usize, on: bool)`

A skeleton shimmers while `on`; off = the still placeholder (also what a theme with motion 0 gets).

### `fn chart(a: *mut app.App, name: str, kind: u32, wpt: usize, hpt: usize) -> usize`

### `fn chart_set(a: *mut app.App, id: usize, vals: *mut f64, n: usize)`

Sets the data (more than 128 values are decimated: means for lines, peaks for bars).

### `fn pager(a: *mut app.App, name: str, pages: usize, wpt: usize, hpt: usize, draw_page: fn(*mut app.App, *mut render.Ctx, usize, f64, f64, f64, f64), on_change: fn(*mut app.App, usize)) -> usize`

### `fn pager_page(a: *mut app.App, id: usize) -> usize`

### `fn pager_show(a: *mut app.App, id: usize, k: usize)`

### `const PGE_COMMIT: u32`

### `fn sheet_setup(a: *mut app.App, name: str, modal: bool, body: fn(*mut app.App, *mut render.Ctx, f64, f64, f64, f64), on_change: fn(*mut app.App, usize)) -> bool`

The sheet of the window (one): `modal` = scrim and the page behind is shut off. `body` paints the content. The marker node (zero size, role dialog, name `name`) is made HERE: call it where the node should stand.

### `fn sheet_snaps(a: *mut app.App, f: *mut f64, n: usize) -> bool`

1..4 ascending fractions of the window height (0.1 .. 1.0); false for a bad list

### `fn sheet_dismiss(a: *mut app.App, on: bool)`

### `fn sheet_on_pointer(a: *mut app.App, f: fn(*mut app.App, u32, f64, f64))`

### `fn sheet_show(a: *mut app.App, snap: usize)`

### `fn sheet_hide(a: *mut app.App)`

### `fn sheet_snap(a: *mut app.App) -> usize`

the snap point it rests at (NONE = closed)

### `fn sheet_visible(a: *mut app.App) -> bool`

### `fn sheet_height(a: *mut app.App) -> f64`

the shown height as a fraction of the window (0 .. 1)

### `fn sheet_body(a: *mut app.App, out: *mut [f64; 4]) -> bool`

the content room / the grab zone in window pixels (x, y, w, h); false when nothing shows

### `fn sheet_handle(a: *mut app.App, out: *mut [f64; 4]) -> bool`

### `fn sheet_node(a: *mut app.App) -> usize`

the scene node of the sheet (NONE before sheet_setup)

### `fn sheet_describe(a: *mut app.App, text: str)`

### `fn sheet_item(a: *mut app.App, role: u32, name: str, x: usize, y: usize, w: usize, h: usize) -> usize`

A part of the body for the screen reader. Returns its index (0..7) or NONE. Rect in points inside the body.

### `fn sheet_item_rect(a: *mut app.App, k: usize, x: usize, y: usize, w: usize, h: usize)`

### `fn propgrid(a: *mut app.App, name: str, wpt: usize, hpt: usize, rows: *mut ctl_propgrid.PgRow, n: usize, on_change: fn(*mut app.App, usize), on_edit: fn(*mut app.App, usize)) -> usize`

### `fn propgrid_event(a: *mut app.App, id: usize) -> u32`

the PGK_* (or PGE_COMMIT) of the last event and its row

### `fn propgrid_row(a: *mut app.App, id: usize) -> usize`

### `fn propgrid_selected(a: *mut app.App, id: usize) -> usize`

### `fn propgrid_select(a: *mut app.App, id: usize, row: usize)`

### `fn propgrid_top(a: *mut app.App, id: usize) -> usize`

### `fn propgrid_set_top(a: *mut app.App, id: usize, top: usize)`

### `fn propgrid_label_pm(a: *mut app.App, id: usize) -> i64`

the label column in permille of the width

### `fn propgrid_inline(a: *mut app.App, id: usize, on: bool)`

the inline editor on / off (off = every edit asks the program: `edit(a, id)`)

### `fn propgrid_cell(a: *mut app.App, id: usize, row: usize, out: *mut [f64; 4]) -> bool`

The value cell of row `row` in window pixels (x, y, w, h); false for a group or a row not shown.

### `fn propgrid_row_rect(a: *mut app.App, id: usize, row: usize, out: *mut [f64; 4]) -> bool`

The row (any kind) at visible position `k` counted from the top, as a rectangle; for tests and automation.

### `fn propgrid_editing(a: *mut app.App) -> bool`

### `fn propgrid_edit_text(a: *mut app.App) -> str`

the text in the inline editor (valid until the next change of it)

### `fn propgrid_commit(a: *mut app.App)`

### `fn propgrid_cancel(a: *mut app.App)`

### `fn propgrid_refresh(a: *mut app.App, id: usize)`

the description of the selected row for the screen reader, after the program changed rows itself

### `const TL_APP: usize`

### `fn range_slider(a: *mut app.App, name: str, wpt: usize, min: i64, max: i64, step: i64, lo: i64, hi: i64, on_change: fn(*mut app.App, usize)) -> usize`

### `fn range_lo(a: *mut app.App, id: usize) -> i64`

### `fn range_hi(a: *mut app.App, id: usize) -> i64`

### `fn set_range_values(a: *mut app.App, id: usize, lo: i64, hi: i64)`

program side: does not call `changed`

### `fn range_focus_thumb(a: *mut app.App, id: usize) -> usize`

which thumb the keys move: ctl_rangeslider.RANGE_LO or ctl_rangeslider.RANGE_HI

### `fn timeline(a: *mut app.App) -> usize`

a new timeline of the window (NONE when TL_APP are taken)

### `fn timeline_ref(a: *mut app.App, id: usize) -> *mut timeline.Timeline`

the timeline to build tracks on (timeline.seq / par / at / stagger ...); a null pointer for a bad id

### `fn timeline_play(a: *mut app.App, id: usize)`

### `fn timeline_pause(a: *mut app.App, id: usize)`

### `fn timeline_stop(a: *mut app.App, id: usize)`

### `fn timeline_value(a: *mut app.App, id: usize, track: usize) -> f64`

### `fn timeline_playing(a: *mut app.App, id: usize) -> bool`

### `fn timeline_finished(a: *mut app.App, id: usize) -> bool`

### `fn timeline_reduced(a: *mut app.App) -> bool`

true while the window's timelines respect reduced motion (they jump to the end)

### `const BREADCRUMB_OVERFLOW: usize`

### `fn spinner(a: *mut app.App, name: str, size_pt: usize) -> usize`

### `fn spinner_on(a: *mut app.App, id: usize, on: bool)`

### `fn spinner_is_on(a: *mut app.App, id: usize) -> bool`

### `fn timepicker(a: *mut app.App, name: str, wpt: usize, h: i64, m: i64, step: i64, h24: bool, on_change: fn(*mut app.App, usize)) -> usize`

### `fn timepicker_hour(a: *mut app.App, id: usize) -> i64`

### `fn timepicker_minute(a: *mut app.App, id: usize) -> i64`

### `fn set_time(a: *mut app.App, id: usize, h: i64, m: i64)`

program side: does not call `changed`

### `fn breadcrumb(a: *mut app.App, name: str, wpt: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn breadcrumb_add(a: *mut app.App, id: usize, label: str) -> bool`

### `fn breadcrumb_clear(a: *mut app.App, id: usize)`

program side: drop every crumb (rebuild the path with breadcrumb_add)

### `fn breadcrumb_event(a: *mut app.App, id: usize) -> usize`

the crumb the user clicked / activated last: its index or BREADCRUMB_OVERFLOW

### `fn infobar(a: *mut app.App, severity: u32, title: str, message: str, wpt: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn infobar_action(a: *mut app.App, id: usize, label: str)`

### `fn infobar_closable(a: *mut app.App, id: usize, on: bool)`

### `fn infobar_event(a: *mut app.App, id: usize) -> u32`

the part the user used last: ctl_infobar.IB_PART_ACTION or IB_PART_CLOSE (the bar hides itself on close)

### `fn infobar_open(a: *mut app.App, id: usize) -> bool`

### `fn infobar_show(a: *mut app.App, id: usize, on: bool)`

program side: show or hide the bar (a hidden bar gives back its role and name)

### `fn stepper(a: *mut app.App, name: str, wpt: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn stepper_add(a: *mut app.App, id: usize, label: str) -> bool`

### `fn stepper_current(a: *mut app.App, id: usize) -> usize`

### `fn stepper_set(a: *mut app.App, id: usize, current: usize, max_reach: usize)`

program side: the active step and the furthest step the user may click to (a linear wizard: current + 1)

### `fn combobox(a: *mut app.App, hint: str, on_pick: fn(*mut app.App, usize)) -> usize`

An editable combobox; returns the field node (NONE when the entries or controls are used up).

### `fn combobox_add(a: *mut app.App, id: usize, text: str) -> bool`

### `fn combobox_open(a: *mut app.App, id: usize) -> bool`

open the list for the text in the field (all items for an empty field); true = it is open

### `fn combobox_close(a: *mut app.App, id: usize)`

### `fn combobox_is_open(a: *mut app.App, id: usize) -> bool`

### `fn combobox_results(a: *mut app.App, id: usize) -> usize`

### `fn combobox_picked(a: *mut app.App, id: usize) -> usize`

the item index of the last pick, NONE = none

### `fn combobox_active(a: *mut app.App, id: usize) -> usize`

the active result row, NONE = the typed text

### `fn combobox_row_text(a: *mut app.App, id: usize, row: usize) -> str`

### `fn combobox_list_node(a: *mut app.App, id: usize) -> usize`

the accessible list node below the field and its row nodes (NONE = no such)

### `fn combobox_item_node(a: *mut app.App, id: usize, r: usize) -> usize`

### `fn combobox_row_rect(a: *mut app.App, id: usize, row: usize, out: *mut [f64; 4]) -> bool`

### `fn combobox_rect(a: *mut app.App, id: usize, out: *mut [f64; 4]) -> bool`

the popup rectangle / of a result row (window pixels); false = closed or not shown

### `fn combobox_count(a: *mut app.App, id: usize) -> usize`

### `fn combobox_top(a: *mut app.App, id: usize) -> usize`

the first result row that shows (the list scrolls)

### `fn size_class(a: *mut app.App) -> u32`

the width class: sizeclass.SC_COMPACT / SC_MEDIUM / SC_EXPANDED

### `fn height_class(a: *mut app.App) -> u32`

### `fn nav_mode(a: *mut app.App) -> u32`

the navigation that fits the width: sizeclass.NAV_BOTTOM / NAV_RAIL / NAV_SIDEBAR

### `fn on_size_class(a: *mut app.App, f: fn(*mut app.App, u32))`

`f(a, width_class)` after the width OR height class changed (during a paint)

### `fn size_columns(a: *mut app.App, min_col: i64, gap: i64, max_cols: usize) -> usize`

how many columns of at least `min_col` dp fit (gap dp between them, at most `max_cols`; at least 1)

### `fn size_dp_width(a: *mut app.App) -> i64`

the window width in dp as of the last paint

### `fn size_changes(a: *mut app.App) -> usize`

how often the class changed since the start (width or height)

### `fn dnd_source(a: *mut app.App, node: usize, kind: u32, ops: u32) -> bool`

`node` can be dragged (a list: its rows). kind = dnd.KIND_*, ops = dnd.OP_* bits it allows. false = 8 are taken.

### `fn dnd_target(a: *mut app.App, node: usize, kinds: u32, ops: u32, tree: bool) -> bool`

`node` takes drops of the kinds (dnd.KIND bits) with the ops it allows; `tree` = a drop may land ON a row.

### `fn dnd_on_start(a: *mut app.App, f: fn(*mut app.App, usize))`

### `fn dnd_on_drop(a: *mut app.App, f: fn(*mut app.App, usize))`

`f(a, target_node)` after a drop that was accepted (read what happened with dnd_effect / dnd_from / ...)

### `fn dnd_ghost(a: *mut app.App, text: str)`

the text of the ghost at the pointer (47 bytes at most)

### `fn dnd_busy(a: *mut app.App) -> bool`

### `fn dnd_cancel(a: *mut app.App)`

### `fn dnd_effect(a: *mut app.App) -> u32`

the last finished drag (valid in `on_drop` and after): effect dnd.OP_*, source node and row (NONE = a plain node), target node, drop gap 0..n between the target's rows, zone dnd.SLOT_*, the row under the pointer

### `fn dnd_from(a: *mut app.App) -> usize`

### `fn dnd_from_row(a: *mut app.App) -> usize`

### `fn dnd_to(a: *mut app.App) -> usize`

### `fn dnd_gap(a: *mut app.App) -> i64`

### `fn dnd_zone(a: *mut app.App) -> u32`

### `fn dnd_to_row(a: *mut app.App) -> usize`

### `fn dnd_drops(a: *mut app.App) -> usize`

accepted drops since the start

### `fn dnd_keyboard(a: *mut app.App) -> bool`

### `fn grid(a: *mut app.App, cols: str, rows: str) -> usize`

Open a grid. NONE if the window is full. Close it with app.end(a).

### `fn grid_cell(a: *mut app.App, child: usize, col: i64, row: i64, cspan: i64, rspan: i64)`

The cell of a child: column/row 0-based (-1 = automatic), spans >= 1.

### `fn grid_gap(a: *mut app.App, g: usize, x: i64, y: i64)`

Space between columns (x) and rows (y), design points.

### `fn grid_pad(a: *mut app.App, g: usize, l: i64, t: i64, r: i64, b: i64)`

### `fn grid_rtl(a: *mut app.App, g: usize, rtl: bool)`

Right-to-left: column 0 on the right.

### `fn grid_name(a: *mut app.App, g: usize, name: str)`

The name a screen reader says for the group.

### `fn accordion(a: *mut app.App, name: str, exclusive: bool, on_change: fn(*mut app.App, usize)) -> usize`

### `fn accordion_section(a: *mut app.App, acc: usize, title: str, open: bool) -> usize`

A section: its header node is the id of the section; its body column is open afterwards.

### `fn accordion_is_open(a: *mut app.App, acc: usize, idx: usize) -> bool`

### `fn accordion_set(a: *mut app.App, acc: usize, idx: usize, open: bool)`

program side (never calls the callback); exclusive groups close the others

### `fn accordion_open_count(a: *mut app.App, acc: usize) -> usize`

### `fn accordion_sections(a: *mut app.App, acc: usize) -> usize`

### `fn toolbar(a: *mut app.App, name: str) -> usize`

Opens the toolbar column and its bar row; fill with toolbar_item, close with toolbar_end.

### `fn toolbar_item(a: *mut app.App, tb: usize, label: str, prio: u32, cb: fn(*mut app.App)) -> usize`

A button in the bar (the bar row must be the open container). prio 0 = never folds, higher = folds earlier.

### `fn toolbar_end(a: *mut app.App, tb: usize)`

Adds the "..." button, builds the panel row with a copy of every item, closes the bar and the toolbar.

### `fn toolbar_width(a: *mut app.App, tb: usize, w: usize)`

Fixes the toolbar's width (design points) instead of following its parent.

### `fn toolbar_folded(a: *mut app.App, tb: usize) -> usize`

How many items are folded now.

### `fn toolbar_is_folded(a: *mut app.App, tb: usize, idx: usize) -> bool`

### `fn toolbar_open(a: *mut app.App, tb: usize) -> bool`

### `fn toolbar_set_open(a: *mut app.App, tb: usize, open: bool)`

Opens / closes the panel with the folded items (only while something is folded).

### `fn toolbar_more(a: *mut app.App, tb: usize) -> usize`

The "..." button of the toolbar (NONE before toolbar_end).

### `const KEY_F2: u32`

### `const TE_NONE: u32`

### `const TE_MOVED: u32`

### `const TE_BEGIN: u32`

### `const TE_COMMIT: u32`

### `const TE_CANCEL: u32`

### `const TE_SORT: u32`

### `fn table(a: *mut app.App, name: str, w: usize, h: usize, cols: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn table_col(a: *mut app.App, id: usize, col: usize, title: str, width: usize, readonly: bool)`

### `fn table_row_header(a: *mut app.App, id: usize, col: usize)`

`col` names its row for a screen reader (row header)

### `fn table_caption(a: *mut app.App, id: usize, label: usize)`

the visible label node that titles the table

### `fn table_add_row(a: *mut app.App, id: usize) -> usize`

### `fn table_set(a: *mut app.App, id: usize, row: usize, col: usize, text: str)`

### `fn table_cell(a: *mut app.App, id: usize, row: usize, col: usize) -> str`

the text of a cell (valid until the cell changes)

### `fn table_rows(a: *mut app.App, id: usize) -> usize`

### `fn table_cursor_row(a: *mut app.App, id: usize) -> usize`

### `fn table_cursor_col(a: *mut app.App, id: usize) -> usize`

### `fn table_set_cursor(a: *mut app.App, id: usize, row: usize, col: usize)`

### `fn table_event(a: *mut app.App, id: usize) -> u32`

### `fn table_event_row(a: *mut app.App, id: usize) -> usize`

### `fn table_event_col(a: *mut app.App, id: usize) -> usize`

### `fn table_sort(a: *mut app.App, id: usize, col: usize, desc: bool)`

### `fn table_sort_col(a: *mut app.App, id: usize) -> usize`

### `fn table_sort_desc(a: *mut app.App, id: usize) -> bool`

### `fn table_editing(a: *mut app.App, id: usize) -> bool`

### `fn table_edit_text(a: *mut app.App, id: usize) -> str`

the text in the cell editor (valid until the next change of it)

### `fn table_cell_rect(a: *mut app.App, id: usize, row: usize, col: usize, out: *mut [f64; 4]) -> bool`

the rectangle of a cell in window pixels (x, y, w, h) while it shows; false = scrolled away

### `fn table_begin(a: *mut app.App, id: usize) -> bool`

### `fn table_commit(a: *mut app.App, id: usize)`

### `fn table_cancel(a: *mut app.App, id: usize)`

### `fn table_edit_caret(a: *mut app.App, id: usize) -> usize`

the caret (byte offset) and the selection anchor in the cell editor (equal = no selection)

### `fn table_edit_anchor(a: *mut app.App, id: usize) -> usize`

### `fn datepicker(a: *mut app.App, name: str, y: i64, m: i64, d: i64, range: bool, on_change: fn(*mut app.App, usize)) -> usize`

### `fn datepicker_start(a: *mut app.App, id: usize) -> i64`

### `fn datepicker_end(a: *mut app.App, id: usize) -> i64`

### `fn datepicker_month(a: *mut app.App, id: usize) -> i64`

the month shown, as y*100 + m

### `fn datepicker_cursor(a: *mut app.App, id: usize) -> i64`

the day with the keyboard cursor

### `fn datepicker_complete(a: *mut app.App, id: usize) -> bool`

the last choice completed the day / range (false while a range waits for its end)

### `fn datepicker_set(a: *mut app.App, id: usize, start: i64, end: i64)`

the program sets the day (single) or the whole range (end 0 = a single day); the month shown follows the start

### `fn datepicker_event(a: *mut app.App, id: usize) -> usize`

### `fn datepicker_day_rect(a: *mut app.App, id: usize, day: i64, out: *mut [f64; 4]) -> bool`

the rectangle of a day (screen design pixels) of the month shown; false when not in the month

### `fn datepicker_arrow_rect(a: *mut app.App, id: usize, part: usize, out: *mut [f64; 4]) -> bool`

the month arrows: ctl_calendar.CAL_PREV / CAL_NEXT

### `fn datepicker_limits(a: *mut app.App, id: usize, lo: i64, hi: i64) -> bool`

The days that can be chosen: lo .. hi as y*10000 + m*100 + d (0 = open end). The cursor is pulled into the range.

### `fn navview(a: *mut app.App, name: str, hpt: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn navview_add(a: *mut app.App, id: usize, icon: i64, label: str, badge: usize) -> bool`

### `fn navview_add_at(a: *mut app.App, id: usize, depth: usize, icon: i64, label: str, badge: usize) -> bool`

A navigation item `depth` levels deep (0 = top level; at most one deeper than the item before; 3 levels).

### `fn navview_header(a: *mut app.App, id: usize, label: str) -> bool`

### `fn navview_selected(a: *mut app.App, id: usize) -> usize`

the selected item (NONE = none)

### `fn navview_select(a: *mut app.App, id: usize, item: usize)`

### `fn navview_set_mode(a: *mut app.App, id: usize, mode: u32)`

ctl_navview.NV_EXPANDED / NV_COMPACT / NV_MINIMAL (by the window size); the node gets the width of the pane

### `fn navview_follow(a: *mut app.App, id: usize)`

the mode that fits the window (sizeclass.NAV_SIDEBAR -> expanded, NAV_RAIL -> compact, NAV_BOTTOM -> minimal)

### `fn navview_toggle(a: *mut app.App, id: usize)`

### `fn navview_open(a: *mut app.App, id: usize) -> bool`

the full pane is shown

### `fn navview_mode(a: *mut app.App, id: usize) -> u32`

### `fn navview_event(a: *mut app.App, id: usize) -> usize`

1 = an item was chosen, 2 = the hamburger / Esc changed the pane

### `fn navview_hamburger_rect(a: *mut app.App, id: usize, out: *mut [f64; 4]) -> bool`

### `fn navview_item_rect(a: *mut app.App, id: usize, item: usize, out: *mut [f64; 4]) -> bool`

### `fn tree(a: *mut app.App, name: str, wpt: usize, hpt: usize, on_change: fn(*mut app.App, usize)) -> usize`

### `fn tree_add(a: *mut app.App, id: usize, depth: usize, label: str, open: bool) -> bool`

items come in pre-order; a depth is at most one deeper than the item before; `open` for branches

### `fn tree_label(a: *mut app.App, id: usize, item: usize) -> str`

the label of tree item `item` ("" when there is none)

### `fn tree_count(a: *mut app.App, id: usize) -> usize`

### `fn tree_visible(a: *mut app.App, id: usize) -> usize`

### `fn tree_selected(a: *mut app.App, id: usize) -> usize`

the selected item (NONE = none)

### `fn tree_select(a: *mut app.App, id: usize, item: usize) -> bool`

### `fn tree_is_open(a: *mut app.App, id: usize, item: usize) -> bool`

### `fn tree_set_open(a: *mut app.App, id: usize, item: usize, open: bool) -> bool`

### `fn tree_event(a: *mut app.App, id: usize) -> usize`

1 = the selection moved, 2 = a branch opened / closed, 3 = Enter on the selection

### `fn tree_item_rect(a: *mut app.App, id: usize, item: usize, out: *mut [f64; 4]) -> bool`

the rectangle of a VISIBLE item (screen design pixels); false when hidden / scrolled out

### `fn flyout(a: *mut app.App, name: str, on_close: fn(*mut app.App, usize)) -> usize`

A flyout (light dismiss). Returns the marker node (the id of all `flyout_*` calls), NONE when the controls are used up.

### `fn teaching_tip(a: *mut app.App, name: str, on_close: fn(*mut app.App, usize)) -> usize`

A teaching tip (title, close button, the page stays live).

### `fn flyout_anchor(a: *mut app.App, id: usize, node: usize)`

the element the panel points at (NONE = no anchor: the panel stands in the middle of the window)

### `fn flyout_text(a: *mut app.App, id: usize, title: str, text: str)`

### `fn flyout_action(a: *mut app.App, id: usize, label: str) -> bool`

up to 3 buttons, the last one is the main one; returns false when full

### `fn flyout_side(a: *mut app.App, id: usize, side: u32)`

the wanted side: ctl_flyout.FL_AUTO / FL_BOTTOM / FL_TOP / FL_START / FL_END (it flips when it does not fit)

### `fn flyout_light(a: *mut app.App, id: usize, on: bool)`

### `fn flyout_open(a: *mut app.App, id: usize) -> bool`

### `fn flyout_close(a: *mut app.App, id: usize)`

closing from the program does not call back

### `fn flyout_enter(a: *mut app.App, id: usize)`

the keyboard goes into an open panel (a flyout has it from the start)

### `fn flyout_is_open(a: *mut app.App, id: usize) -> bool`

### `fn flyout_reason(a: *mut app.App, id: usize) -> u32`

why it closed last: ctl_flyout.RS_*

### `fn flyout_picked(a: *mut app.App, id: usize) -> usize`

the action that closed it last (0..2), NONE = none

### `fn flyout_dir(a: *mut app.App, id: usize) -> u32`

where the panel stands from the anchor after the flip: ctl_flyout.D_*

### `fn flyout_rect(a: *mut app.App, id: usize, out: *mut [f64; 4]) -> bool`

the panel rectangle in window pixels (false when closed)

### `fn flyout_part_rect(a: *mut app.App, id: usize, part: usize, out: *mut [f64; 4]) -> bool`

a part: ctl_flyout.FL_BODY (the panel) / FL_CLOSE / FL_ACT0 + i

### `fn flyout_part_node(a: *mut app.App, id: usize, part: usize) -> usize`

the button node for the screen reader: FL_CLOSE / FL_ACT0 + i (NONE when there is none)

### `fn flyout_focus(a: *mut app.App, id: usize) -> usize`

the part with the keyboard ring: ctl_flyout.FL_NONE / FL_CLOSE / FL_ACT0 + i

### `fn flyout_event(a: *mut app.App, id: usize) -> usize`

how often the user closed it

## fui.appicon

### `const BUTTON_SIZE: usize`

### `fn icon_button(a: *mut app.App, icon: i64, label: str, on_click: fn(*mut app.App)) -> usize`

## fui.appwin

### `const SLOT_MAX: usize`

### `fn supported() -> bool`

### `fn open(title: str, w: usize, h: usize) -> *mut app.App`

### `fn on_close(a: *mut app.App, f: fn(*mut app.App))`

### `fn close(a: *mut app.App)`

### `fn alive(a: *mut app.App) -> bool`

### `fn count() -> usize`

### `fn at(index: usize) -> *mut app.App`

## fui.appshot

command line + one-frame screenshot for fui.app programs.

### `fn bench_target(list: usize)`

the virtual list `--bench` scrolls (3 rows per frame) and times

### `fn opt_value(start: u64, name: str) -> u64`

the C string after option `name` (0 = not given)

### `fn opt_text(start: u64, name: str, other: str) -> str`

The value of an option as text, `other` when it was not given.

### `fn has_flag(start: u64, name: str) -> bool`

### `fn opt_dark(start: u64) -> bool`

dark unless `--theme light`

### `fn load_data(start: u64, name: str, out: *mut rt.Buf) -> bool`

### `fn finish(a: *mut app.App, start: u64, w0: usize, h0: usize) -> i32`

theme + accent, then run the window or take the one-frame picture

## fui.kitdata

READ A JSON FILE AND WALK IT, in a few calls (for app screens and demos).

### `const NONE: u32`

### `struct Doc`

### `fn load(name: str) -> *mut Doc`

### `fn root(d: *mut Doc) -> u32`

### `fn get(d: *mut Doc, node: u32, key: str) -> u32`

the member `key` of an object

### `fn at(d: *mut Doc, node: u32, k: usize) -> u32`

the `k`-th element of an array

### `fn count(d: *mut Doc, node: u32) -> usize`

### `fn text(d: *mut Doc, node: u32) -> str`

### `fn num(d: *mut Doc, node: u32) -> i64`

### `fn float(d: *mut Doc, node: u32) -> f64`

### `fn path(d: *mut Doc, p: str) -> u32`

a node by dotted path "a.b.c" (NONE if a part is missing)

### `fn value(d: *mut Doc, node: u32) -> i64`

a true/false as 1/0, a number as itself, anything else 0

### `fn flag(d: *mut Doc, node: u32) -> bool`

a JSON true -> true (anything else, a missing key too, is false)

