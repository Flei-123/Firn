# Services contract v1 (`lib/services`)

Roadmap r1411 (M2, docs/FOUNDATION-PLAN in projects_kb). ONE API for the platform services an app needs beyond a
window: **file**, **clipboard**, **dialog**, **storage**. Notifications stay in `std.toast` (later `svcnotify`).

The contract WRAPS what exists; it builds nothing twice:

| service | native (Linux / Windows / Android) | browser (`wasm32-browser`) |
|---|---|---|
| file open | `std.dialog.open_file(s)` + `std.fs.read_file` | `plat.webdialog.web_dialog_file` (upload, `<input type=file>`) |
| file save | `std.dialog.save_file` + `std.fs.write_atomic`; Android `plat.fileio.fio_share` | `plat.webdownload.web_download` (download) |
| clipboard | `std.clipboard` (copy_text / paste_text) | `plat.webclip` (write sync, read async) |
| dialog | `std.dialog.message` / `confirm` | `plat.webdialog.web_dialog_message` |
| storage | one file per key under `appkit.platform.plat_dir(DIR_DATA, app)`/`services/` | host `store_get` / `store_set` (localStorage), `plat.web` |

## Modules

| module | path | role |
|---|---|---|
| `services.svc` | `lib/services/svc.fi` | status codes, capabilities, app name, request ids, the reply queue (`poll`), `host_event` |
| `services.svcfile` | `lib/services/svcfile.fi` | `open`, `save` |
| `services.svcclip` | `lib/services/svcclip.fi` | `copy_text`, `paste_text` |
| `services.svcdialog` | `lib/services/svcdialog.fi` | `message`, `confirm` |
| `services.svcstore` | `lib/services/svcstore.fi` | `get`, `set`, `remove`, `has` |
| `services.svcdir` | `lib/services/svcdir.fi` | `list`, `pick`, `next_entry`, `push_entry`, `DirEntry` |
| `services.svcmut` | `lib/services/svcmut.fi` | `make_dir`, `rename`, `remove` (file or empty folder), `valid_name`; new statuses `EXISTS`, `NOT_EMPTY`; web `NO_BACKEND` |
| `fui.fsbackend` | `lib/fui/fsbackend.fi` | app-side choice between `svcdir`/`svcmut` and the in-memory `fui.memtree`; `native_available()` = `CAP_DIR_LIST` and `CAP_DIR_MUTATE` |
| backend (native) | `lib/services/svcos.fi` | wraps std.dialog / std.fs; clipboard in `services.svcclipos` |
| backend (Windows) | `lib/services/svcos.fi` (same file as native) | `std.dialog` win32 (comdlg32 / user32), `std.clipboard` win32 |
| backend (Android) | `lib/@android/services/svcos.fi` | Storage Access Framework and `AlertDialog` on the activity `org.firn.FirnPick` (`plat.android.pickreq`); clipboard through `std.clipboard` (ClipboardManager) |
| backend (browser) | `lib/@web/services/svcos.fi` | wraps plat.webdialog / webclip / webdownload / plat.web store; `from_web_event` |
| backend (OrientOS) | not in this repo: Osum `kernel/user/services/svcosum.fi` (below) | |

Apps import the four service modules (and `svc` for `poll`); `svcos` is picked by the compiler's platform directory
(`lib/@web/` first for `wasm32-browser`, like `std.clipboard`). fUi binds through its own adapter `lib/fui/services*.fi`.

## Error model

Every call returns an `i32` status, never crashes, never blocks longer than the user's answer to a dialog (on
Android it does not block at all).
Numbers 0-3 are the ones of `std.dialog`.

| const | value | meaning |
|---|---|---|
| `svc.OK` | 0 | done (sync) / request started (async: a reply follows) |
| `svc.CANCELED` | 1 | the user closed the dialog |
| `svc.NO_BACKEND` | 2 | this system cannot do it (no display, no helper, no host import); see `caps()` |
| `svc.FAILED` | 3 | tried, did not work (I/O error, host refused) |
| `svc.BUSY` | 4 | a request is still open (browser: one file open, one clipboard read; Android: ONE question to the user of any kind) |
| `svc.NOT_FOUND` | 5 | storage key absent; clipboard empty or of another type |
| `svc.INVALID` | 6 | bad argument (key/app name rules, size limit) |

`svc.status_name(s) -> str` gives `"ok"`, `"canceled"`, `"no-backend"`, `"failed"`, `"busy"`, `"not-found"`, `"invalid"`.

## Calls and replies

| call | answer | |
|---|---|---|
| `svcfile.open(accept, multiple, id: *mut u32) -> i32` | **reply** `OP_FILE_ITEM`…, `OP_FILE_END` | |
| `svcfile.save(name, mime, p, n, id: *mut u32) -> i32` | **reply** `OP_FILE_SAVED` | the content is copied before the call returns |
| `svcdialog.message(kind, title, text, buttons, id: *mut u32) -> i32` | **reply** `OP_ANSWER` | |
| `svcdialog.confirm(title, text, id: *mut u32) -> i32` | **reply** `OP_ANSWER` | `ANS_YES` / `ANS_NO` |
| `svcclip.paste_text(id: *mut u32) -> i32` | **reply** `OP_CLIP_TEXT` | browser clipboard read is a promise |
| `svcclip.copy_text(s) -> i32` | at once | browser: allowed inside a user gesture |
| `svcstore.get(key, out: *mut rt.Buf) -> i32`, `set(key, value: str)`, `remove(key)`, `has(key) -> bool` | at once | |
| `svcdir.list(path, out: *mut rt.Buf) -> i32` | at once | `OK`, `NOT_FOUND`, `DENIED`, `NOT_DIR`, `INVALID`, `NO_BACKEND` (web) |
| `svcdir.pick(id: *mut u32) -> i32` | **reply** `OP_DIR_PICKED` | web only: the user picks a directory, its tree becomes listable (see below); native `NO_BACKEND` |
| `svcdir.next_entry(buf, pos: *mut usize, e: *mut DirEntry) -> bool` | at once | records `name`, `is_dir`, `is_link`, `broken`, `size`, `mtime_ns`; name valid while `buf` lives |

Everything that asks the user is request + reply on EVERY backend. The request returns `OK` and a request id (> 0);
`NO_BACKEND`, `BUSY`, `INVALID` and `FAILED` mean that no reply will come. The outcome (including `CANCELED`) arrives as
`svc.Reply` through `svc.poll`. Where the answer exists at once (Linux, Windows, browser dialogs and downloads) it is
queued before the request returns, so the SAME loop works everywhere:

```
import std.rt
import services.svc
import services.svcfile

var id: u32 = 0 as u32
if svcfile.open(".txt,.md", true, &id) == svc.OK { ... }
var r: svc.Reply = svc.reply_new()
while svc.poll(&r) {                 // each frame / wake; never wait in a loop for a reply
    if r.op == svc.OP_FILE_ITEM { /* r.index, r.status, rt.buf_str(&r.name), r.data */ }
    if r.op == svc.OP_FILE_END { /* r.status OK (r.index = count) | CANCELED | FAILED */ }
    if r.op == svc.OP_FILE_SAVED { /* r.status OK (r.name) | CANCELED | FAILED */ }
    if r.op == svc.OP_ANSWER { /* r.status OK: r.index = ANS_* | CANCELED (closed without a button) */ }
    if r.op == svc.OP_CLIP_TEXT { /* r.status OK: r.data = UTF-8 | NOT_FOUND */ }
}
svc.reply_free(&r)
```

```
struct Reply { id: u32, op: u32, status: i32, index: u32, name: rt.Buf, data: rt.Buf, path: rt.Buf }
fn reply_new() -> Reply
fn reply_free(r: *mut Reply)
fn poll(r: *mut Reply) -> bool          // false = queue empty; r's buffers are cleared and refilled
fn pending() -> usize                   // queued replies
fn open_requests() -> usize             // requests still waiting for their answer
```

Ops: `OP_FILE_ITEM` (1) one opened file, `OP_FILE_END` (2) end of a file open, `OP_CLIP_TEXT` (3) clipboard text,
`OP_DIR_PICKED` (4), `OP_FILE_SAVED` (5), `OP_ANSWER` (6).

`poll` and `pending` first let the backend collect what arrived since the last call (`svcos.os_pump`, only Android has
something to do there). An app that wants a reply without user input wakes itself while it waits
(`app.set_extra_wake`).

Host events (browser): the page loop hands every `web.WE_DIALOG` / `web.WE_CLIP` to
`svcos.from_web_event(e: *mut hostev.HostEvent) -> bool` (true = consumed). The portable form, present in every backend,
is `svc.host_event(kind, status, id, q: str, p: u64, n: usize) -> bool` (kind `svc.HOST_DIALOG` / `svc.HOST_CLIP`,
fields as in `plat.hostev.HostEvent`); native and Android backends answer `false`.
A file item is any WE_DIALOG while a file open is waiting, except `"color"`, `"notify-click"`, `"notify-close"`.

## Capabilities

`svc.caps() -> u32`, a bit set, decided at run time (a native program without a display has no dialogs):

| bit | const | native Linux | Windows | Android (app with a window) | browser | OrientOS (Osum `svcosum`) |
|---|---|---|---|---|---|---|
| 1 | `CAP_FILE_OPEN` | dialog backend (zenity/kdialog/dialogd) | yes | yes (`--pick` APK) | yes | with `/bin/dialogd` |
| 2 | `CAP_FILE_SAVE` | dialog backend | yes | yes (`--pick` APK) | yes (download) | with `/bin/dialogd` |
| 4 | `CAP_CLIP_WRITE` | `std.clipboard` backend != none | yes | yes (ClipboardManager) | yes | with `xfer` |
| 8 | `CAP_CLIP_READ` | same | yes | yes (only the app in front may read) | yes (async, may ask permission) | with `xfer` |
| 16 | `CAP_DIALOG` | dialog backend | yes | yes (`--pick` APK) | yes (alert/confirm) | with `/bin/dialogd` |
| 32 | `CAP_STORAGE` | yes | yes | yes | yes | yes |
| 64 | `CAP_ASYNC_HOST` | no | no | yes: replies arrive later | yes: replies need host events | yes (declared; replies queued at once today) |
| 128 | `CAP_DIR_LIST` | yes | yes | yes (app files dir) | yes (picked tree only) | no |
| 256 | `CAP_DIR_PICK` | no | no | no | yes | no |
| 512 | `CAP_DIR_MUTATE` | yes | yes | yes (app files dir) | no | no |

Measured: Linux 703 with helpers / 672 headless, Windows 684 headless (Wine), browser 511
(`tools/services/conformance.sh`); Android app 767 (`tools/services/android_live.sh`, emulator).

`svc.has(cap) -> bool`, `svc.backend_name() -> str` (`"native"`, `"web"`, `"android"`).
A call whose capability is missing answers `NO_BACKEND` and changes nothing (the conformance test checks exactly that).

## Target x service x status

`ok` = runs and is checked by the named gate; `compile` = only compiled; `no` = answers `NO_BACKEND`; `-` = not built.

| service | native Linux | Windows (Wine) | browser | Android (emulator) | OrientOS (Osum) |
|---|---|---|---|---|---|
| file open | ok (dialog helper) | ok (comdlg32 under Wine, `win_live.py`, `dialog_check_win.py`) | ok (upload) | ok (`android_live.sh`) | ok (`dialogd`, Osum gate `svcconf`) |
| file save | ok | ok | ok (download) | ok | ok |
| clipboard | ok (`xclip` stand-in) | ok (headless caps) | ok (async) | ok (between two apps) | ok (`xfer`) |
| dialog (message/confirm) | ok | ok | ok | ok | ok (`dialogd`) |
| storage | ok | ok | ok (localStorage) | ok | ok |
| dir list | ok | ok | ok (picked tree) | compile | - |
| dir pick | no | no | ok | no | - |
| dir mutate | ok | ok | no | compile | - |
| gate | `conformance.sh` (dev, release-safe, release-fast) | `conformance.sh` + Wine | `conformance.sh` + `tools/wasm/run.mjs` | `conformance.sh` compile, `android_live.sh` (in `tools/android/accept.sh`) | Osum `svcconf`, `servicesguest` |

One fUi app on all of them: `examples/fui_apps/svcdemo` (open, save, copy, paste, message, confirm, storage counter, directory
list through `fui.services`); `fui build examples/fui_apps/svcdemo --targets native,web --verify` is part of
`tools/fui/fuibuild.sh`.

## Windows and Android

- Windows: the native backend, unchanged: `GetOpenFileName` / `GetSaveFileName` (file), `MessageBox` (message, confirm),
  the clipboard of user32. `tools/services/conformance.sh` builds the conformance program with
  `--target=x86_64-windows` and runs it under Wine on a private Xvfb with `FIRN_SERVICES_HEADLESS=1`
  (that env var removes the dialog capabilities on every native system): caps 684 (storage, clipboard, dir list, dir
  mutate), 25 checks.
- Windows with the REAL dialogs: `tools/services/win_live.py` runs `tools/services/win_live_main.fi` (one service call
  per run: `svcfile.open` / `save`, `svcdialog.message` / `confirm`, `svcclip`) under Wine, caps 703. A second program,
  `tools/dialog/pilot_main.fi`, finds the dialog window by its title (`Open`, `Save`, `svc-message`, `svc-confirm`) and
  presses it with window messages (`WM_COMMAND` 1 = OK, 2 = Cancel, 6 = Yes, 7 = No; `WM_SETTEXT` into the file name box
  1148). 21 checks: caps full and headless; open (typed name, Cancel, two names for `multiple`), save (typed path writes
  the content, Cancel writes nothing), all four message kinds, every button set and answer, confirm Yes / No,
  clipboard copy then paste. `conformance.sh` runs it after the headless leg; `tools/desktop/run.sh` step 15d too.
  Folder choice has no service call on desktop (`svcdir.pick` is browser and Android only); `std.dialog.pick_folder`
  is covered by `tools/dialog/dialog_check_win.py`. The dialogs are Wine's comdlg32, not Microsoft's.
- Android: every question to the user runs on the invisible activity `org.firn.FirnPick`, which Firn writes into
  `classes.dex` (`tools/android/servicedex_main.fi`; build the APK with `tools/android/build.sh --pick`,
  `screenapp.sh` does). Open = `ACTION_OPEN_DOCUMENT` (accept list mapped to MIME types; one unknown extension offers
  every file), save = `ACTION_CREATE_DOCUMENT`, message/confirm = `AlertDialog` with the buttons OK / Cancel / Yes / No
  (English). No storage permission is needed. Limits: one question at a time (`BUSY`, the app's own photo or
  attachment picker counts); 20 MB per open (all files together) and per save (more = `FAILED`); at most 64 files;
  dialog text up to 4096 UTF-16 units; a question asked while the app is in the background answers `FAILED`.
  A rotation or a trip to the home screen keeps the open dialog and its answer. An app activity started on top while
  a question is open (a notification tap, `am start` with another intent) covers it: the request stays open until that
  activity is closed. If Android kills the whole app process the question is gone with it. `std.dialog` (blocking) stays `NO_BACKEND` on Android: the app thread must not wait.
  Checked by `tools/services/conformance.sh` (compile, `x86_64-android` and `aarch64-android`) and on the emulator by
  `tools/services/android_live.sh`. NOT tested on a real phone.

## Directory listing in the browser

A page has no file system, so `svcdir.list` works on a VIRTUAL tree the user hands over with `svcdir.pick(&id)`:

- Path form: `/<picked name>/sub/file`; `/` lists the picked directory. Relative paths answer `NOT_FOUND`.
- Reply `svc.OP_DIR_PICKED`: `status` `OK` (`index` = entries, `name` = `/<picked name>`) or `CANCELED` (the old tree stays).
- Picker: `showDirectoryPicker` when the browser has it, else `<input webkitdirectory>` (empty directories are missing there).
- Host answers (`svc.HOST_DIALOG`): `status` `DIALOG_DIR_ITEM` (3: `q` = path relative to the pick, `id` 1 = directory,
  `p/n` = 16 octets size + mtime in ms, little endian), `DIALOG_DIR_END` (4, `id` = count), `DIALOG_DIR_CANCEL` (5).
- Limits: 100000 entries per pick; one pick at a time (`BUSY`). Host import `firn_web_dialog_dir` (module `plat.webdir`).

## Rules and limits

- `svc.set_app(name) -> i32`: app name 1-64 octets `[A-Za-z0-9._-]` (default `"firn-app"`). Storage is per app.
- Storage key: 1-64 octets `[A-Za-z0-9._-]`, not starting with `.`; value UTF-8 text up to 64 KiB (localStorage
  stores strings; binary data: encode with `std.base64`). An empty value is the same as `remove`.
- Native storage: file `<plat_dir(DIR_DATA, app)>/services/<key>`, written with `fs.write_atomic`.
  Browser storage: localStorage key `firn.svc.<app>.<key>`.
- `accept` of `svcfile.open`: `""` (every file) or a comma list of extensions `".png,.jpg"`. Native turns it into the
  std.dialog filter `"Files|*.png;*.jpg|All files|*"`; the browser hands it to `<input accept>`.
- A browser gives a file's NAME and CONTENT, never a path; so does the contract on every backend (`r.name` = base name). A backend that does know the file additionally sets `r.path` (native file replies);
  a browser and Android leave it empty. Never hand `path` to web content.
- File size: native reads up to 256 MiB per file (more = `FAILED` item).
- Reply queue: 32-octet record head, then name, data and path, each padded to 4 octets, so every head is 4-aligned
  (aarch64 / wasm loads stay aligned for names of any length).

## Firn-page contract (Certus) compatibility

No new host import. The browser backend uses only imports that `demos/webdemo/firn.js` already answers
(`firn_web_dialog_file`, `firn_web_dialog_message`, `firn_web_download`, `firn_web_clip_write/read`,
`firn_web_store_get/set`) and the exports `firn_web_dialog` / `firn_web_clip` of `plat.web`. A page that does not import
`lib/services` has exactly the imports it had: Firn-page contract v1 (6 `firn`, 1 `env`, 5 `certus.fetch*`) is
unchanged. Certus does not answer the `firn_web_*` service imports yet, so a services page does not start there.

### Proposal (not agreed with Certus): capability `services`, contract v1.1

- ADDITIVE: contract v1 pages stay valid; nothing changes for a page that does not ask for it.
- A page declares it (meta tag `firn-capabilities` containing `services`); Certus then answers the seven imports above
  and calls the exports `firn_web_dialog` / `firn_web_clip` for the async answers. Undeclared use is refused at load.
- Certus answers: file open through its own file chooser (name + content, never a path), save as a download, clipboard
  text only, storage per page origin and app name, message/confirm as modal browser dialogs.
- Tracked for Certus in projects_kb/certus/FIRN-WEB.md; until it lands, `svc.caps()` on a v1 host is what the page sees.

## OrientOS backend

Firn has no OrientOS platform directory: `compiler/src/target.rs` `platform_dir()` knows `@web`, `@android`, `@windows`
and `@linux` only, Osum builds with its own profiles (kernel / app) from the Firn pin in `vendor/firn`, and Firn module
names are global by last component. So the backend is NOT `lib/@orientos/services/svcos.fi`; it lives in the Osum repo
(`docs/services-orientos.md` there) behind the same call shapes:

| Firn contract | Osum | state |
|---|---|---|
| `lib/services/svc*.fi` (rules, queue) | `lib/services/svcrules.fi`, `svcqueue.fi` (same status codes 0-6, same 28-octet reply heads) | done |
| `svcos` backend | `kernel/user/services/svcosum.fi`: `caps copy_text paste_text message confirm file_open file_save store_* poll pending` | done, gate `svcconf` (41 checks), `servicesguest` |
| file open/save, message, confirm | `/bin/dialogd` started per request, answer in `<app folder>/services/dialog-<id>.reply` (answer line, name line, content); same line protocol as `std.dialog` with `FIRN_DIALOG=service` | done |
| clipboard (text, 16 KiB) | transfer service `kernel/user/xfer.fi` (`set_text`, `get_text`, bus op SET/GET); there is no `clipd` | done |
| storage | files `/data/<app>/services/<key>`, atomic via `/.tmp` + rename (NOT `/user/<app>/...`) | done |
| `svcdir` / `svcmut` | none | missing: `CAP_DIR_LIST`/`CAP_DIR_MUTATE` stay off; fUi apps must use `fui.fsbackend` memory mode |
| `svc.host_event` | none | missing: replies are queued before the call returns |

Differences from the native backend: one item for `multiple`; no `BUSY`. Osum still has the OLD call shapes for the
three questions: `file_save` queues `OP_FILE_ITEM` (name) + `OP_FILE_END` instead of `OP_FILE_SAVED`, and `message` /
`confirm` return their answer through a pointer instead of `OP_ANSWER`. Moving Osum to this contract is open. Merging the two code bases (Osum modules named like the Firn ones, Firn `lib/@osum/` directory
selected by a new target) needs a compiler target and an Osum pin lift: roadmap items in the fUi project.

## Tests

- `tools/services/conformance.fi`: the conformance test, ONE source: per capability "works" or "answers
  NO_BACKEND"; storage round trip; async file/clip replies (native: queued at once; browser: host events simulated
  through `svc.host_event`).
- `tests/6705_services_headless.fi` (test.sh section 3, every build level): starts itself with its own `APPKIT_HOME`
  and no display; headless capabilities, storage inside `APPKIT_HOME`, reply queue with odd name/data lengths.
- `tools/services/conformance.sh`: runs it natively (no display; stand-in zenity + clipboard helper) and as
  `wasm32-browser` under `tools/wasm/run.mjs` (which answers the service imports with in-memory stand-ins).
