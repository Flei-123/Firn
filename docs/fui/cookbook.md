# fUi cookbook

Every block marked `firn` is a complete program. The gate `tools/fui/docs_gate.sh` compiles all of them for Linux and the browser.

To try one: `fui new demo --template blank`, replace `demo/main.fi` with the block, then `cd demo && fui run`.

Basics: the window is `a`; a callback of a control is `fn(a: *mut app.App, id: usize)`, of a button `fn(a: *mut app.App)`.
Firn has no closures, so node ids and state live in `static mut`. Every container (`column`, `row`, `card`) is closed with `app.end`.

## Settings page

```firn
import fui.app
import fui.appctl

static mut STATUS: usize = 0

fn changed(a: *mut app.App, id: usize) {
    app.set_text(a, STATUS, "Not saved yet")
}

fn save(a: *mut app.App) {
    app.set_text(a, STATUS, "Saved")
}

fn main() -> i32 {
    let a: *mut app.App = app.window("Settings", 420, 360)
    app.card(a)
    let network: usize = appctl.toggle(a, "Wi-Fi", true, changed)
    appctl.checkbox(a, "Start with the system", false, changed)
    appctl.slider(a, "Volume", 0, 100, 40, changed)
    let language: usize = appctl.dropdown(a, "Language", changed)
    appctl.dropdown_add(a, language, "English")
    appctl.dropdown_add(a, language, "German")
    appctl.tooltip(a, network, "Turns the wireless adapter on or off")
    app.end(a)
    app.button(a, "Save", save)
    STATUS = app.label(a, "", 0)
    return app.run(a)
}
```

## List and detail

`app.list` with `app.list_item` suits a few dozen rows; `app.chosen` returns the node `list_item` gave for the row. For thousands use `app.vlist_new` (see [controls](controls.md#lists-and-tables)).

```firn
import fui.app

static mut LIST: usize = 0
static mut DETAIL: usize = 0
static mut REPORT: usize = 0
static mut INVOICE: usize = 0

fn picked(a: *mut app.App) {
    let row: usize = app.chosen(a, LIST)
    if row == REPORT {
        app.set_text(a, DETAIL, "Report: finished on Monday.")
    } else if row == INVOICE {
        app.set_text(a, DETAIL, "Invoice: waiting for payment.")
    }
}

fn main() -> i32 {
    let a: *mut app.App = app.window("Documents", 560, 320)
    app.row(a)
    LIST = app.list(a)
    REPORT = app.list_item(a, "", "Report", "Monday", "", picked)
    INVOICE = app.list_item(a, "", "Invoice", "Tuesday", "", picked)
    app.end(a)
    DETAIL = app.label(a, "Choose a document", 0)
    app.end(a)
    return app.run(a)
}
```

## Dialog

One dialog is open at a time. The answer is `appctl.ANS_OK` or `appctl.ANS_CANCEL`.

```firn
import fui.app
import fui.appctl

static mut STATUS: usize = 0

fn answered(a: *mut app.App, answer: u32) {
    if answer == appctl.ANS_OK {
        app.set_text(a, STATUS, appctl.dialog_text(a))
    } else {
        app.set_text(a, STATUS, "Cancelled")
    }
}

fn rename(a: *mut app.App) {
    appctl.input(a, "Rename", "New name", "draft", answered)
}

fn main() -> i32 {
    let a: *mut app.App = app.window("Dialog", 420, 300)
    app.button(a, "Rename", rename)
    STATUS = app.label(a, "", 0)
    return app.run(a)
}
```

## Context menu

Right click, the menu key or Shift+F10 opens it.

```firn
import fui.app
import fui.appctl

static mut STATUS: usize = 0

fn copy(a: *mut app.App, id: usize) {
    app.set_text(a, STATUS, "Copied")
}

fn main() -> i32 {
    let a: *mut app.App = app.window("Context menu", 360, 240)
    let file: usize = app.label(a, "Right click this file", 0)
    let menu: usize = appctl.popup_menu(a)
    appctl.menu_item(a, menu, "file.copy", "Copy", copy)
    appctl.context_menu(a, file, menu)
    STATUS = app.label(a, "", 0)
    return app.run(a)
}
```

## Background work

The window has one thread. Cut long work into short slices and let the window timer run them:
`tick` does one slice and answers true when the picture changed; `wait` says in milliseconds when to wake again (-1 = never).

```firn
import fui.app
import fui.appctl

const STEPS: i64 = 100
const SLICE_MS: i64 = 16

static mut BAR: usize = 0
static mut DONE: i64 = 0
static mut RUNNING: bool = false

fn tick(ud: u64, now: i64) -> bool {
    if !RUNNING {
        return false
    }
    DONE += 1
    RUNNING = DONE < STEPS
    unsafe { appctl.set_value(ud as *mut app.App, BAR, DONE) }
    return true
}

fn wait(ud: u64, now: i64) -> i64 {
    if RUNNING {
        return SLICE_MS
    }
    return 0 - 1
}

fn start(a: *mut app.App) {
    DONE = 0
    RUNNING = true
}

fn main() -> i32 {
    let a: *mut app.App = app.window("Background work", 360, 200)
    BAR = appctl.progress(a, "Progress", 0, STEPS, 0)
    app.button(a, "Start", start)
    unsafe { app.set_extra_wake(a, a as u64, tick, wait) }
    return app.run(a)
}
```

To wait for a socket or a pipe instead of a timer, use `app.set_pump` (native only, see `lib/fui/looppump.fi`).

## Theme switch

```firn
import fui.app
import fui.appctl

static mut DARK: usize = 0

fn switched(a: *mut app.App, id: usize) {
    app.set_dark(a, appctl.checked(a, id))
}

fn main() -> i32 {
    let a: *mut app.App = app.window("Theme", 360, 200)
    DARK = appctl.toggle(a, "Dark mode", false, switched)
    return app.run(a)
}
```
