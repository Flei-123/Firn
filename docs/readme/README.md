# docs/readme

Pictures of the top `README.md`, each for light and dark mode.

- `rust.svg`: drawn from `bench/rust_suite_baseline.json` by `python3 bench/rust_chart.py`; gate `readme_chart`.
- `ridgeline-*.png`, `dashboard-*.png`: taken by the programs themselves. Build `examples/fui_apps/ridgeline` or
  `dash`, then run it inside `examples/fui_apps` (the fonts are in `data/` there):
  `ridgeline --theme dark --size 1200x760 --shot ridgeline-dark.png`.

The code examples of the README are checked by `bash tools/llmdoc/check.sh README.md`.
