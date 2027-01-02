# tools/wasm

Node and headless-Chromium test harnesses for `--target=wasm32-browser`.

## Entry points
- `run.mjs` / `thread_worker.mjs`: Node CLI host implementing `firn.*` (including `firn.thread_spawn` over `worker_threads` + shared `WebAssembly.Memory`) and minimal `env.*` capability stubs (`services_host.mjs`).
- `program_exit.mjs`: exit cell shared by all threads of a program: `firn.exit` in any thread ends the whole program.
- `apphost.mjs`: node host for fUi apps (software canvas to PPM, scripted input `click:/text:/key:`, per-app storage folder); same input script as OrientOS `wasmhost --input=`.
- `abicheck.sh` + `app_abi_imports.txt`: the one app ABI (tiers core/ext/gpu). Gate: examples build, imports inside the list, notebook app runs in node (test.sh step 153). OrientOS half: Osum `tools/wasmhost/abi.sh`.
- `run.sh`: Native-vs-WASM comparison gate across `tests/`, plus `wat2wasm` octet check, dispatch fallback, and `gc_soak.sh`.
- `test_threads.sh`: Focused compiler + binary + `wasm-validate --enable-threads` + `wat2wasm` + multi-threaded runtime check for `0xFE` atomics, shared memory, and `tests/{834,860,861,862}_*.fi`.
- `cdp.py`: THE headless Chromium driver (DevTools protocol, file server, input, screenshots); `onedriver.sh` turns red on a second copy. `report.py`: the OK/FAILED lines.
- `webcheck.py` / `appcheck.py` / `gpucheck.py` / `editorcheck.py` / `kitcheck.py` / `touchcheck.py`: pixel and interaction checks against `demos/webdemo/` and `demos/webapp/` (run by `webdemo.sh`, `appdemo.sh`, `screenapps.sh`).
- `screenapps.sh`: every screen app as wasm, pixel-equal to the native shot.
- `shot.py` (`weblib.sh` `web_shot`, `tools/fui/ds_ref/shot.sh`): one screenshot, taken on the page's ready signal (`body[data-ready]` of `firn.js`), error when blank; `picture.py` says what blank is. `shotgate.sh` (`tools/fui/run.sh`) proves it with a late, an unpainted and a silent page.
- `sizegate.sh` + `size_budget.tsv` (`tools/fui/run.sh`): web build size of the settings and gallery apps and of the font downloads (`@fonts`) against a fixed budget.
- `webfonts.py` (`weblib.sh` `web_site_prepare`): writes the page fonts as `.ttf.gz` without hinting and glyph names; `webfonts_check.py` (run by `sizegate.sh`) proves characters, outlines, advances and licence records unchanged. Needs python3 fontTools.
- `ariagate.sh`: the accessibility tree a screen reader gets from a canvas program (`ariacheck.py`, `probe/aria_app.fi`, and the settings screen app).
- `inputgate.sh` (`tools/fui/run.sh` 18p5d): operates the apps through `page.py` -- `screeninput.py` (screen apps), `menucheck.py` (context menus), `servicecheck.py` (svcdemo), `phonecheck.py` (emulated phone: soft keyboard focus; Shift/Ctrl+click; programs in `probe/`) -- and proves it can turn red.
- `threadcheck.py`: the browser half of `test_threads.sh`.

## Related docs
- `docs/wasm-host-abi.md`: Binding host ABI contract shared by browsers, Node (`run.mjs`), and OrientOS `wasm-host`.
- `repaintarea.sh` (`repaintarea.py`): painted and presented area per frame of `tools/fui/repaintarea_main.fi` in Chromium (measurement, no verdict).
