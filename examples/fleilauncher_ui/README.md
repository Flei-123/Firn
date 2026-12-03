# fleilauncher_ui

The FleiLauncher front end (frame, side bar, Home, Mods, Server sync, Friends, Mod Creator, Settings) rebuilt in fUi with mock data and no back end.
Counterpart of the Tauri/Svelte mock in the comparison `docs/compare/FLEILAUNCHER-RUST-VS-FIRN.md`.

- Entry: `src/main.fi`; one module per screen (`flhome`, `flmods`, `flsync`, `flfriends`, `flcreator`, `flsettings`), shell in `flshell`, routing in `flrouter`, shared state in `flstate`, mock data access in `fldata`, text fields in `flfields`, optional frame log in `flperf`.
- Data (read next to the exe from `data/`): `launcher.json` (written by `tools/compare/fleilauncher/gen_mock_data.py`), `creator.json`, `logo-green.webp`, `default-profile.jpg`, `steve.png`.
- Build: `FIRNLIB=lib firnc --target=x86_64-windows --opt-level=release-fast -o FleiLauncherFirn.exe examples/fleilauncher_ui/src/main.fi`
- Screenshot: `FUI_DATA_DIR=examples/fleilauncher_ui/data app --shot out.png --size 1180x760 --tab 0..5 [--results] [--scroll N]`
- Frame log: `app --perf <file>` writes `start_us duration_us` per paint.
- Widgets added for it: `lib/fui/kitpill.fi`, avatar picture in `kitapp.account_draw`.
