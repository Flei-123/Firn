# lib/mc/options/store — options.txt

Purpose: load and save the client's settings in the format of vanilla 1.20.1 (`key:value`, vanilla keys and value texts).

| File | Job |
|---|---|
| `opt_file.fi` | the file: where it is, find a key, replace our lines and keep the others |
| `opt_codec.fi` | one value: our integer <-> vanilla text |
| `opt_store.fi` | all options of `opt_defs` plus the language |

Callers: `mc_launch_cfg` (options), `mc_keybinds` (`key_*` lines). Tests: `tests/5950_mc_options.fi`, `tests/8240_mc_options_txt.fi`.
