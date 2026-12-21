# tools/wasm

Node and headless-Chromium test harnesses for `--target=wasm32-browser`.

## Entry points
- `run.mjs` / `thread_worker.mjs`: Node CLI host implementing `firn.*` (including `firn.thread_spawn` over `worker_threads` + shared `WebAssembly.Memory`) and minimal `env.*` capability stubs (`services_host.mjs`).
- `apphost.mjs`: node host for fUi apps (software canvas to PPM, scripted input `click:/text:/key:`, per-app storage folder); same input script as OrientOS `wasmhost --input=`.
- `abicheck.sh` + `app_abi_imports.txt`: the one app ABI (tiers core/ext/gpu). Gate: examples build, imports inside the list, notebook app runs in node (test.sh step 153). OrientOS half: Osum `tools/wasmhost/abi.sh`.
- `run.sh`: Native-vs-WASM comparison gate across `tests/`, plus `wat2wasm` octet check, dispatch fallback, and `gc_soak.sh`.
- `test_threads.sh`: Focused compiler + binary + `wasm-validate --enable-threads` + `wat2wasm` + multi-threaded runtime check for `0xFE` atomics, shared memory, and `tests/{834,860,861,862}_*.fi`.
- `webcheck.py` / `appcheck.py` / `gpucheck.py` / `editorcheck.py` / `kitcheck.py` / `touchcheck.py`: Headless-Chromium pixel and interaction checks against `demos/webdemo/` and `demos/webapp/`.

## Related docs
- `docs/wasm-host-abi.md`: Binding host ABI contract shared by browsers, Node (`run.mjs`), and OrientOS `wasm-host`.
