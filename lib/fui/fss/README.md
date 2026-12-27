# lib/fui/fss

CSS-subset style sheet reader for fUi. Text in, `fui.sheet` rules out (selector, specificity, inheritance and transition values stay in `lib/fui/sheet.fi`; widgets keep reading `style.Style`).

| File | Job |
|---|---|
| `fss_text.fi` | byte cursor with line/column, comment skipping, UTF-8 to code points |
| `fss_report.fi` | error codes, messages, `line:col` reports |
| `fss_atoms.fi` | value tokens (numbers, idents, colours, functions), `--variables`, `var()` expansion on top of `css.tok` |
| `fss_color.fi` | colour values (hex, `rgb()`, `rgba()`, names, theme roles) |
| `fss_value.fi` | typed readers over atoms (length, time, angle, percent) |
| `fss_props*.fi` | one handler per property (`box`, `glass`, `space`, `layout`, `text`, `motion`) and the name registry in `fss_props.fi` |
| `fss_sel.fi` | selector list to `sheet.Sel` |
| `fss_env.fi` | per-load settings (font family aliases, flat-gradient flag) |
| `fss_load.fi` | statement scanner, `load` / `load_file` |
| `fss_live.fi` | hot reload: watcher plus fixed rule range in the sheet |
| `fss_embed.fi` | a sheet built into the program (`__include_str`), every target |
| `fss_app.fi` | `fui.app` glue: `attach`, `attach_built_in` (web variant: lib/@web/fui/fss), `cls`, `ident` |

Callers: `examples/fui_apps/fss_demo`, `lib/fui/appshot.fi` (`--resize-check`). Tests: `tests/6960..6963_fui_fss_*.fi`, `tools/fui/run.sh` section FSS. Format and decision: `docs/fui-style.md`.
