# tools/compare/fleilauncher

Tooling for `docs/compare/FLEILAUNCHER-RUST-VS-FIRN.md`.

- `gen_mock_data.py <out.json>`: the one mock data set used by both variants (profiles, mods, search hits, friends, versions).
- `metrics.py <firn> <tauri-mock-dir> <original-dir> <out.json>`: lines of code (via `tools/ui-compare/loc.py`), file counts, npm packages, fUi library closure.
- `measure.ps1`: runs on the Windows laptop (cold start, memory with child processes, idle CPU, navigation, optional window screenshots).
- `frames.ps1`: scroll test with injected wheel events and frame log evaluation.
