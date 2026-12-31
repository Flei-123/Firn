# lib/mc/options — the client's options

| File | Job |
|---|---|
| `opt_defs.fi` | the table: id, saved key, language key, kind, range, vanilla default. An option is listed only when something reads it. |
| `opt_chat.fi`, `opt_prefs.fi` | the options as chat look / as Client Information |
| `key_latch.fi`, `wheel.fi` | toggle sneak/sprint, scroll sensitivity |
| `ui/` | the screens: `optui` (frame), `optui_pages` (which option stands where), `optui_label`, `optui_lang` |

Values live in `mc.mc_opts.Opts` (`opts_slot(o, id)`) and are saved in the launcher configuration.
Effects are applied in `client/cl_options.apply_opts`.

A new option: one line in `opt_defs`, its page in `optui_pages`, its effect in `apply_opts`.

Test: `tests/5950_mc_options.fi`. Gate: `tools/mc/menu/run_options.sh`.
