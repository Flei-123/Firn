# fui build -- one source, native + web + android + windows

`fui` (tools/fui/cli/fui) creates a fUi app and builds it for every target from the SAME source.

## Quickstart

One-time setup: `fui` on the PATH and a compiler. `FIRN` is your Firn checkout.

```
export PATH="$FIRN/tools/fui/cli:$PATH"
export FIRNC="$FIRN/compiler/target/release/firnc"
```

From an empty folder:

```
fui new hello
cd hello
fui build --targets native,web --verify
```

Result (`hello/dist/`):

- `native/hello` -- X11 executable (+ `native/data/`)
- `web/index.html` -- serve with `python3 -m http.server -d dist/web 8000`
- `verify/` -- native shots (light, dark) and the Chromium shot; `--verify` fails with exit 3 when more than the limit of pixels differ

Run it: `./dist/native/hello`.

## Project layout

```
hello/
  firn.package   Firn manifest: package, version, start, source
  fui.app        fUi manifest (below)
  main.fi        the app
  data/          assets, read by NAME only (kitdata.load("greeting.json"))
```

`fui.app` keys (all optional, `key value` per line, `#` starts a comment line):

| key | default | meaning |
|---|---|---|
| `title` | package name | page title, Android label |
| `size` | `1100x700` | window size for the verify shots |
| `data` | `data` | assets directory, relative to the project |
| `targets` | `native web` | targets built without `--targets` |
| `limit` | `0.5` | allowed differing pixels in percent for `--verify` |
| `opt` | `release-safe` | firnc optimisation level |
| `android_id` | `com.fleitec.fui.<package>` | Android application id |

Data is found by name: native via `$FUI_DATA_DIR`, then `<exe>/data`; web and Android as page/APK assets. Never open paths from app code.

## Commands

```
fui new <name> [--template counter|blank|settings|files] [--dir DIR]
fui run [DIR] [--target native|web] [--opt LEVEL] [-- APP ARGS]
fui dev [DIR] [--target native|web] [--opt LEVEL] [-- APP ARGS]
fui build [DIR] [--targets native,web,android,windows] [--out DIR] [--verify] [--limit PCT] [--opt LEVEL] [--abi ABI]
fui verify [DIR] [--targets native,web,android] [--out DIR] [--limit PCT] [--abi ABI]
fui targets
```

- `fui run` builds into `<DIR>/dist` and starts the window, or serves the web build on `127.0.0.1` and prints the URL. The app or server replaces the `fui` process, so stopping it leaves nothing behind.
- `fui dev` polls the sources (project, data, `lib/fui`), rebuilds and restarts on change; in the browser reload the page. A failed build is printed and the previous program keeps running. The environment variable `FUI_STATE` names a file that survives restarts (`fui.hotreload` `state_save` / `state_load`).
- `fui` is the entry for app authors. `firn new NAME --app` and `firn build --target ...` only call it; `firn run` is for plain native programs and cannot start a web build.
- `fui verify` compares native and web pictures (default). `--targets android` installs the built APK on an emulator and checks that it starts (`tools/android/screensmoke.sh`, needs SDK, emulator and the AVD template; exit 4 without them). `fui build --targets android --verify` does both steps.
- `fui new` templates: `counter` (default: label, button, data file), `blank` (one label), `settings` and `files` (copies of `examples/fui_apps/tpl_settings` / `tpl_files` with their slim icon set). A template is a folder in `tools/fui/cli/template/` (`size` = window size, optional `source` = repo folder whose `*.fi` files are copied); `common/` is added to every one.
- Targets: `native` (alias `linux`), `web`, `android`, `windows` (`x86_64-windows`, needs the mingw `ld`; output `windows/<package>.exe` + `data/`). `firn build --target web|android|windows|linux|all` calls this CLI (`docs/ONE-APP-ALL-PLATFORMS.md`).
- `--verify` checks for chromium and python3 BEFORE building (exit 4).
- `--out` defaults to `<DIR>/dist`; layout `native/`, `web/`, `android/`, `verify/`.
- `android` needs the NDK and SDK build-tools (`NDK`, `SDK`, see tools/android/build.sh); output `android/<package>-<abi>.apk`, default ABI x86_64, `--abi arm64` for a phone.
- `fui targets` lists the registered targets (one file per target in `tools/fui/cli/targets/`) and whether they work on this machine.

## Exit codes

| code | meaning |
|---|---|
| 0 | ok |
| 1 | build failed |
| 2 | usage error |
| 3 | verification failed (pixel gate or emulator smoke) |
| 4 | tool or target unavailable (firnc, chromium, Android SDK or emulator) |
| 5 | manifest error |

## Under the hood

- native: `firnc --package DIR`; web: `tools/wasm/weblib.sh` (shared with `tools/wasm/screenapps.sh`), `wasm32-browser`; android: `tools/android/screenapp.sh`.
- Pixel compare: `tools/wasm/screencmp.py` (the better of the light and dark native shot counts).
- Gate: `bash tools/fui/fuibuild.sh` (stage 18p8 of `tools/fui/run.sh`).
- The apps `editor`, `notes`, `files` in `examples/fui_apps/` carry the same two manifests: `fui build examples/fui_apps/editor --targets native,web --verify --out /tmp/x`.
- The apps `fm` and `files` verify at `limit 0.5` and measure 0.00 %. Both go through `fui.appshot.finish`, which sets the launcher look (`kitcolor.kit_navy`) natively and registers it with `app.set_look` so the page applies the same look when the browser picks light or dark. Without it the page ended on the plain theme (blue selection) while the native shot was green.
- `fm` needs a file system: `fsbackend.native_available()` (`CAP_DIR_LIST` and `CAP_DIR_MUTATE`) decides between the real tree and the in-memory sample tree (`fui.memtree`, seed `examples/fui_apps/data/fm_seed.txt`). A page has a picked tree only, so it runs on the sample tree.
- Golden: `tools/fui/golden_fm/fm_light.png` (native `--sample` shot, checked in run.sh stage 18p7b).
