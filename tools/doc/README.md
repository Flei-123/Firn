# tools/doc

Documentation generators.

- `firn_doc.py` (`firn doc`): API documentation of a package, file or library module; `parse.py`, `render.py`.
- `fui_catalog.py` + `fui_controls.spec`: `docs/fui/controls.md`.
- `fui_api.sh`: `docs/fui/api.md`.
- `fui_snippets.py`: extracts the programs of the cookbook. `verify_hrefs.py`: Markdown links.

Gate: `bash tools/fui/docs_gate.sh` (run by `tools/fui/fuibuild.sh`).
