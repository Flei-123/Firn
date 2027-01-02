# lib/mc/options — the client's options

| File | Job |
|---|---|
| `opt_defs.fi` | the table: id, options.txt key and value type, language key, kind, range, vanilla default. An option is listed only when something reads it. |
| `opt_chat.fi`, `opt_prefs.fi` | the options as chat look / as Client Information |
| `text_backdrop.fi` | "Text Background": the plate colour every HUD and name tag draw site asks for |
| `key_latch.fi`, `wheel.fi` | toggle sneak/sprint, scroll sensitivity |
| `store/` | `options.txt` in the vanilla format (options and key binds) |
| `ui/` | the screens: `optui` (frame), `optui_pages` (which option stands where), `optui_label`, `optui_lang` |

Values live in `mc.mc_opts.Opts` (`opts_slot(o, id)`) and are saved by `store/` in `options.txt` next to the launcher configuration.
Effects are applied in `client/cl_options.apply_opts`, or read where they act (bobbing, tilt, clouds, lightning, chat links, focus pause).

A new option: one line in `opt_defs`, its page in `optui_pages`, its effect in `apply_opts`.

Tests: `tests/5950_mc_options.fi`, `tests/8240_mc_options_txt.fi`. Gates: `tools/mc/play/run_option_effects.sh`, `run_chat_options.sh`, `tools/mc/menu/run_options.sh`, `run_options_keys.sh` (keys against the vanilla class).
