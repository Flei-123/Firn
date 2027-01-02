# lib/fui/aria

The web's accessibility bridge, platform-neutral part: the a11y tree (`lib/fui/a11y.fi`) as records,
only the changed ones per frame. No second model: everything is read through `fui.a11y`.

| file | task |
|---|---|
| `aria_walk` | the tree in document order, one record per node (`Source` = the program behind it) |
| `aria_rows` | virtual list rows, table cells and column headers; hooked in by programs with lists |
| `aria_record` | ids and the wire form (fields 0x1F, records 0x1E) |
| `aria_diff` | a hash per element; changed and removed ones leave |

Callers: `lib/@web/fui/ariaweb.fi` (exports for the loader), reached from `fui.screenbridge` (screen
apps) and `fui.appbridge` (`fui.app`). The DOM side is `demos/webdemo/webaria.js`. Actions of an App
go through `lib/fui/app/app_a11y_act.fi`, shared with AT-SPI.

The mirror is off until a reader asks (hidden button "Enable screen reader support", `?a11y=1`, or the
remembered choice); until then no frame pays for it.

Gate: `bash tools/wasm/ariagate.sh` (headless Chromium's accessibility tree).
