# tools/wasm

Node and headless-Chromium test harnesses for `--target=wasm32-browser`.

## Entry points
- `run.mjs` / `thread_worker.mjs`: Node CLI host implementing `firn.*` (including `firn.thread_spawn` over `worker_threads` + shared `WebAssembly.Memory`) and minimal `env.*` capability stubs (`services_host.mjs`).
- `run.sh`: Native-vs-WASM comparison gate across `tests/`, plus `wat2wasm` octet check, dispatch fallback, and `gc_soak.sh`.
- `test_threads.sh`: Focused compiler + binary + `wasm-validate --enable-threads` + `wat2wasm` + multi-threaded runtime check for `0xFE` atomics, shared memory, and `tests/{834,860,861,862}_*.fi`.
- `webcheck.py` / `appcheck.py` / `gpucheck.py` / `editorcheck.py` / `kitcheck.py` / `touchcheck.py`: Headless-Chromium pixel and interaction checks against `demos/webdemo/` and `demos/webapp/`.

## Related docs
- `docs/wasm-host-abi.md`: Binding host ABI contract shared by browsers, Node (`run.mjs`), and OrientOS `wasm-host`.
